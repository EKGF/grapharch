"""Exercise the scheduled-rebuild skip decision with inert HTTP."""

import io
import json
from pathlib import Path
import re
import textwrap
import unittest
from urllib.error import HTTPError, URLError


ROOT = Path(__file__).resolve().parents[2]
WORKFLOW = ROOT / '.github/workflows/publish-repository-pages.yml'
REVISION = 'a' * 40
GRAPHARCH_REVISION = 'b' * 40


def freshness_program():
    """Extract the one freshness program from its named workflow step."""
    lines = WORKFLOW.read_text(encoding='utf-8').splitlines()
    identifiers = [index for index, line in enumerate(lines) if line.strip() == 'id: freshness']
    if len(identifiers) != 1:
        raise AssertionError('Expected one canonical step id: freshness')
    start = identifiers[0]
    while not lines[start].startswith('      - '):
        start -= 1
    end = identifiers[0] + 1
    while end < len(lines) and not (lines[end].strip()
                                    and len(lines[end]) - len(lines[end].lstrip()) <= 6):
        end += 1
    step = lines[start:end]
    if '        shell: python' not in step:
        raise AssertionError('The freshness step must use shell: python')
    body = []
    for line in step[step.index('        run: |') + 1:]:
        if line.strip() and len(line) - len(line.lstrip()) <= 8:
            break
        body.append(line)
    namespace = {'__name__': 'under_test'}
    exec(compile(textwrap.dedent('\n'.join(body)), str(WORKFLOW) + ':freshness', 'exec'),
         namespace)
    return namespace


class FakeResponse(io.BytesIO):
    def __init__(self, body, status=200):
        super().__init__(body)
        self.status = status

    def getcode(self):
        return self.status


def receipt(**changes):
    value = {
        'repository': 'EKGF/example',
        'revision': REVISION,
        'source': '.',
        'grapharch_version': '0.3.1',
        'grapharch_revision': GRAPHARCH_REVISION,
    }
    value.update(changes)
    return value


class PagesFreshness(unittest.TestCase):
    def setUp(self):
        program = freshness_program()
        self.live_receipt = program['live_receipt']
        self.site_is_current = program['site_is_current']

    def current(self, live):
        return self.site_is_current(live, 'EKGF/example', REVISION, '0.3.1', GRAPHARCH_REVISION)

    def fetch(self, outcome):
        requested = []

        def open_url(request, timeout=None):
            requested.append(request.full_url)
            if isinstance(outcome, Exception):
                raise outcome
            return outcome

        return self.live_receipt('https://ekgf.github.io/example', open_url=open_url), requested

    def test_matching_revision_and_generator_skip(self):
        self.assertTrue(self.current(receipt()))

    def test_newer_generator_version_rebuilds(self):
        self.assertFalse(self.current(receipt(grapharch_version='0.3.0')))

    def test_different_generator_revision_rebuilds(self):
        self.assertFalse(self.current(receipt(grapharch_revision='c' * 40)))

    def test_new_source_revision_rebuilds(self):
        self.assertFalse(self.current(receipt(revision='d' * 40)))

    def test_other_repository_rebuilds(self):
        self.assertFalse(self.current(receipt(repository='EKGF/other')))

    def test_missing_receipt_rebuilds(self):
        self.assertFalse(self.current(None))

    def test_unknown_installed_generator_rebuilds(self):
        self.assertFalse(self.site_is_current(receipt(), 'EKGF/example', REVISION, '', ''))

    def test_receipt_is_read_from_the_site_root(self):
        live, requested = self.fetch(FakeResponse(json.dumps(receipt()).encode()))
        self.assertEqual(live, receipt())
        self.assertEqual(requested, ['https://ekgf.github.io/example/grapharch-build.json'])

    def test_unreadable_receipts_mean_build(self):
        for outcome in (
            HTTPError('https://x/', 404, 'Not Found', {}, None),
            URLError('offline'),
            TimeoutError('slow'),
            FakeResponse(b'{not json'),
            FakeResponse(b'[]'),
            FakeResponse(b'{}', status=203),
            FakeResponse(b' ' * 20000),
        ):
            with self.subTest(outcome=outcome):
                live, _ = self.fetch(outcome)
                self.assertIsNone(live)


class FreshnessWorkflowContract(unittest.TestCase):
    def test_only_scheduled_public_runs_can_skip(self):
        workflow = WORKFLOW.read_text(encoding='utf-8')
        self.assertIn("if: github.event_name == 'schedule' && "
                      "steps.destination.outputs.publish == 'true'", workflow)

    def test_skip_compares_with_the_installed_generator(self):
        workflow = WORKFLOW.read_text(encoding='utf-8')
        self.assertLess(workflow.index('id: grapharch'), workflow.index('id: freshness'))
        self.assertIn('GRAPHARCH_VERSION: ${{ steps.grapharch.outputs.version }}', workflow)
        self.assertIn('EXPECTED_REVISION: ${{ github.sha }}', workflow)

    def test_skip_suppresses_build_and_deployment(self):
        workflow = WORKFLOW.read_text(encoding='utf-8')
        self.assertIn("publish: ${{ steps.destination.outputs.publish == 'true' && "
                      "steps.freshness.outputs.current != 'true' }}", workflow)
        gated = re.findall(r"if: .*steps\.freshness\.outputs\.current != 'true'", workflow)
        self.assertEqual(len(gated), 3)


if __name__ == '__main__':
    unittest.main()
