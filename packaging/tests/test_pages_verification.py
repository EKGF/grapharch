"""Exercise the canonical post-deployment verifier with inert HTTP and clocks."""

import io
import json
from pathlib import Path
import tempfile
import textwrap
import unittest
from urllib.error import HTTPError
from urllib.parse import urljoin


ROOT = Path(__file__).resolve().parents[2]
WORKFLOW = ROOT / '.github/workflows/publish-repository-pages.yml'


def verification_program():
    """Extract the one verifier program from its named workflow step."""
    lines = WORKFLOW.read_text(encoding='utf-8').splitlines()
    identifiers = [index for index, line in enumerate(lines)
                   if line.strip() == 'id: verification']
    if len(identifiers) != 1:
        raise AssertionError('Expected one canonical step id: verification')
    identifier = identifiers[0]
    start = identifier
    while start >= 0 and not lines[start].startswith('      - '):
        start -= 1
    end = identifier + 1
    while end < len(lines):
        if lines[end].strip() and len(lines[end]) - len(lines[end].lstrip()) <= 6:
            break
        end += 1
    step = lines[start:end]
    if '        shell: python' not in step:
        raise AssertionError('The verification step must use shell: python')
    run = step.index('        run: |')
    body = []
    for line in step[run + 1:]:
        if line.strip() and len(line) - len(line.lstrip()) <= 8:
            break
        body.append(line)
    program = textwrap.dedent('\n'.join(body))
    namespace = {'__name__': 'under_test'}
    exec(compile(program, str(WORKFLOW) + ':verification', 'exec'), namespace)
    verify = namespace.get('verify_publication')
    if not callable(verify):
        raise AssertionError('The canonical program must expose verify_publication')
    return verify


class FakeClock:
    def __init__(self):
        self.value = 0.0
        self.sleeps = []

    def now(self):
        return self.value

    def sleep(self, seconds):
        if seconds <= 0 or seconds == float('inf'):
            raise AssertionError('Readiness polling must advance a bounded clock')
        self.sleeps.append(seconds)
        self.value += seconds


class FakeResponse(io.BytesIO):
    def __init__(self, body, url):
        super().__init__(body)
        self.status = 200
        self.url = url
        content_type = 'application/octet-stream'
        if url.endswith('/') or url.endswith('.html'):
            content_type = 'text/html'
        elif url.endswith('.json'):
            content_type = 'application/json'
        self.headers = {'Content-Type': content_type}

    def getcode(self):
        return self.status

    def geturl(self):
        return self.url


class FakeHTTP:
    def __init__(self, routes):
        self.routes = dict(routes)
        self.calls = []

    def __call__(self, request, timeout=None):
        url = getattr(request, 'full_url', request)
        self.calls.append((url, timeout))
        if len(self.calls) > 200:
            raise AssertionError('Verifier did not stop at its readiness deadline')
        response = self.routes.get(url, 404)
        if isinstance(response, list):
            current = response[0]
            if len(response) > 1:
                response.pop(0)
            response = current
        if isinstance(response, int):
            raise HTTPError(url, response, 'fixture HTTP status', {}, None)
        return FakeResponse(response, url)


class PagesVerification(unittest.TestCase):
    def setUp(self):
        self.verify = verification_program()
        self.temporary = tempfile.TemporaryDirectory(prefix='grapharch-pages-verification-')
        self.addCleanup(self.temporary.cleanup)
        self.site = Path(self.temporary.name) / 'site'
        self.site.mkdir()
        self.page_url = 'https://legra-ai.github.io/example/'
        self.repository = 'legra-ai/example'
        self.revision = 'a' * 40
        self.receipt = {
            'repository': self.repository,
            'revision': self.revision,
            'source': '.',
            'grapharch_version': '0.2.41',
            'grapharch_revision': 'b' * 40,
        }
        self.files = {
            'index.html': (
                b'<!doctype html><html><head>'
                b'<link rel="stylesheet" href="assets/site.css">'
                b'<link rel="stylesheet" href="https://cdn.example.invalid/external.css">'
                b'</head><body><script src="assets/site.js"></script>'
                b'<img src="images/logo.svg"></body></html>'
            ),
            'grapharch-build.json': json.dumps(self.receipt).encode(),
            'assets/site.css': b'body { color: green; }',
            'assets/site.js': b'console.log("current source");',
            'images/logo.svg': b'<svg xmlns="http://www.w3.org/2000/svg"/>',
        }
        for relative, body in self.files.items():
            path = self.site / relative
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(body)
        self.clock = FakeClock()
        self.http = FakeHTTP({self.site_url(path): body
                              for path, body in self.files.items()})

    def site_url(self, path):
        return self.page_url if path == 'index.html' else urljoin(self.page_url, path)

    def check(self, **overrides):
        arguments = {
            'site_root': self.site,
            'page_url': self.page_url,
            'repository': self.repository,
            'revision': self.revision,
            'timeout_seconds': 2,
            'open_url': self.http,
            'now': self.clock.now,
            'sleep': self.clock.sleep,
        }
        arguments.update(overrides)
        return self.verify(**arguments)

    def replace_receipt(self, *, local=False, **changes):
        body = json.dumps(dict(self.receipt, **changes)).encode()
        if local:
            (self.site / 'grapharch-build.json').write_bytes(body)
        else:
            self.http.routes[self.site_url('grapharch-build.json')] = body

    def assert_readiness_failure(self):
        with self.assertRaises(TimeoutError):
            self.check()
        self.assertTrue(self.clock.sleeps)
        self.assertLessEqual(self.clock.value, 2)

    def test_matching_artifact_receipt_and_root_assets_pass_without_external_fetches(self):
        self.assertEqual(self.check(), 5)
        self.assertEqual(self.clock.sleeps, [])
        requested = {url for url, _ in self.http.calls}
        self.assertEqual(requested, {self.site_url(path) for path in self.files})
        self.assertNotIn('https://cdn.example.invalid/external.css', requested)

    def test_transient_404_then_the_exact_publication_passes(self):
        self.http.routes[self.page_url] = [404, self.files['index.html']]
        self.assertEqual(self.check(), 5)
        self.assertTrue(self.clock.sleeps)
        self.assertLessEqual(self.clock.value, 2)

    def test_persistent_404_is_bounded_and_fails(self):
        self.http.routes[self.page_url] = 404
        self.assert_readiness_failure()
        for _, timeout in self.http.calls:
            self.assertGreater(timeout, 0)
            self.assertLessEqual(timeout, 2)

    def test_missing_live_asset_is_not_a_successful_publication(self):
        self.http.routes[self.site_url('assets/site.js')] = 404
        self.assert_readiness_failure()

    def test_stale_source_receipt_retries_then_fails(self):
        self.replace_receipt(revision='c' * 40)
        self.assert_readiness_failure()

    def test_stale_receipt_then_current_receipt_passes(self):
        receipt_url = self.site_url('grapharch-build.json')
        stale = json.dumps(dict(self.receipt, revision='c' * 40)).encode()
        self.http.routes[receipt_url] = [stale, self.files['grapharch-build.json']]
        self.assertEqual(self.check(), 5)
        self.assertTrue(self.clock.sleeps)

    def test_receipt_must_match_the_entire_built_metadata(self):
        self.replace_receipt(grapharch_version='0.0.0')
        self.assert_readiness_failure()

    def test_wrong_live_repository_fails_without_readiness_polling(self):
        self.replace_receipt(repository='elsewhere/another-project')
        with self.assertRaises(ValueError):
            self.check()
        self.assertEqual(self.clock.sleeps, [])

    def test_wrong_artifact_repository_fails_before_http(self):
        self.replace_receipt(local=True, repository='elsewhere/another-project')
        with self.assertRaises(ValueError):
            self.check()
        self.assertEqual(self.http.calls, [])
        self.assertEqual(self.clock.sleeps, [])

    def test_invalid_live_receipt_json_fails_without_readiness_polling(self):
        self.http.routes[self.site_url('grapharch-build.json')] = b'{invalid json'
        with self.assertRaises(ValueError):
            self.check()
        self.assertEqual(self.clock.sleeps, [])

    def test_index_and_assets_must_match_the_built_bytes(self):
        for path in ('index.html', 'assets/site.css', 'assets/site.js', 'images/logo.svg'):
            with self.subTest(path=path):
                self.http = FakeHTTP({self.site_url(name): body
                                      for name, body in self.files.items()})
                self.clock = FakeClock()
                self.http.routes[self.site_url(path)] = b'previous publication bytes'
                self.assert_readiness_failure()

    def test_missing_built_asset_is_an_invalid_artifact_before_http(self):
        (self.site / 'assets/site.js').unlink()
        with self.assertRaises((ValueError, FileNotFoundError)):
            self.check()
        self.assertEqual(self.http.calls, [])
        self.assertEqual(self.clock.sleeps, [])

    def test_asset_paths_must_stay_inside_the_project_site(self):
        for asset in ('../outside.js', '/outside.js', '%2e%2e/outside.js'):
            with self.subTest(asset=asset):
                html = f'<html><script src="{asset}"></script></html>'.encode()
                (self.site / 'index.html').write_bytes(html)
                self.http = FakeHTTP({self.page_url: html})
                self.clock = FakeClock()
                with self.assertRaises(ValueError):
                    self.check()
                self.assertEqual(self.http.calls, [])
                self.assertEqual(self.clock.sleeps, [])

    def test_empty_final_asset_cannot_succeed_after_the_readiness_deadline(self):
        final_asset = self.site_url('images/logo.svg')
        (self.site / 'images/logo.svg').write_bytes(b'')
        self.http.routes[final_asset] = b''

        def delayed_final_response(request, timeout=None):
            response = self.http(request, timeout=timeout)
            if getattr(request, 'full_url', request) == final_asset:
                self.clock.value = 3
            return response

        with self.assertRaises(TimeoutError):
            self.check(open_url=delayed_final_response)
        self.assertEqual(self.clock.sleeps, [])

    def test_malformed_live_commit_identities_fail_without_readiness_polling(self):
        for changes in (
            {'revision': 'not-a-commit'},
            {'grapharch_revision': 'not-a-generator-commit'},
        ):
            with self.subTest(changes=changes):
                self.clock = FakeClock()
                self.http = FakeHTTP({self.site_url(path): body
                                      for path, body in self.files.items()})
                self.replace_receipt(**changes)
                with self.assertRaises(ValueError):
                    self.check()
                self.assertEqual(self.clock.sleeps, [])

    def test_invalid_publication_context_is_rejected_before_http(self):
        for arguments in (
            {'page_url': ''},
            {'page_url': 'http://legra-ai.github.io/example/'},
            {'page_url': 'https:///example/'},
            {'repository': ''},
            {'repository': 'not-a-repository'},
            {'revision': ''},
            {'revision': 'a' * 39},
            {'revision': 'g' * 40},
            {'timeout_seconds': 0},
            {'timeout_seconds': -1},
            {'timeout_seconds': float('inf')},
            {'timeout_seconds': float('nan')},
        ):
            with self.subTest(arguments=arguments):
                with self.assertRaises(ValueError):
                    self.check(**arguments)
                self.assertEqual(self.http.calls, [])
                self.assertEqual(self.clock.sleeps, [])


if __name__ == '__main__':
    unittest.main()
