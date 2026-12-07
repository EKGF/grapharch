"""The Action resolves the latest release independently of its implementation."""
import importlib.util
import io
import json
import urllib.error
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).parents[1]))
SPEC = importlib.util.spec_from_file_location(
    'action_selection', Path(__file__).parents[1] / 'action_selection.py')
selection = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(selection)

RELEASE = '595e55913096cb7f39633189ef67f5d916ef4dcc'
ROOT = Path(__file__).resolve().parents[2]


def git(root, *arguments):
    return subprocess.check_output(['git', '-C', str(root), *arguments], text=True).strip()


def committed_checkout(root, version='0.2.8'):
    subprocess.run(['git', 'init', '-q', str(root)], check=True)
    (root / 'Cargo.toml').write_text(f'[package]\nname = "grapharch"\nversion = "{version}"\n')
    git(root, 'add', '.')
    git(root, '-c', 'user.name=Fixture', '-c', 'user.email=fixture@example.org',
        'commit', '-qm', 'fixture')
    return git(root, 'rev-parse', 'HEAD')


class UnconsultedCheckout:
    """Explicit selections must not depend on the Action's own source."""

    def version(self):
        raise AssertionError('explicit selection consulted the action version')

    def commit(self):
        raise AssertionError('explicit selection consulted the action commit')

    def require_commit(self, revision):
        raise AssertionError('explicit release selection inspected the action checkout')


class LatestRelease(unittest.TestCase):
    def request(self, request, timeout):
        self.assertEqual(timeout, 30)
        path = request.full_url.removeprefix('https://api.github.com/repos/EKGF/grapharch/')
        self.requests.append(path)
        if path == 'releases/latest':
            body = self.release
        elif path == 'commits/v0.2.99':
            body = {'sha': 'a' * 40}
        else:
            self.fail(f'unexpected API request: {path}')
        return io.BytesIO(json.dumps(body).encode())

    def setUp(self):
        self.requests = []
        self.release = {'tag_name': 'v0.2.99', 'draft': False, 'prerelease': False}

    def test_moving_action_selects_latest_release_instead_of_its_checkout(self):
        with patch('urllib.request.urlopen', side_effect=self.request):
            chosen = selection.EngineSelection.resolve('', UnconsultedCheckout())
        self.assertEqual((chosen.kind, chosen.version, chosen.revision),
                         ('release', '0.2.99', 'a' * 40))
        self.assertEqual(self.requests, ['releases/latest', 'commits/v0.2.99'])

    def test_latest_is_resolved_again_for_every_run(self):
        with patch('urllib.request.urlopen', side_effect=self.request):
            for _ in range(2):
                selection.EngineSelection.resolve('', UnconsultedCheckout())
        self.assertEqual(self.requests.count('releases/latest'), 2)

    def test_invalid_release_never_falls_back_to_the_action_checkout(self):
        for key, value in [('tag_name', 'main'), ('draft', True), ('prerelease', True)]:
            with self.subTest(key=key):
                previous = self.release[key]
                self.release[key] = value
                with patch('urllib.request.urlopen', side_effect=self.request), self.assertRaises(ValueError):
                    selection.EngineSelection.resolve('', UnconsultedCheckout())
                self.release[key] = previous

    def test_api_failure_never_falls_back_to_the_action_checkout(self):
        with patch('urllib.request.urlopen', side_effect=OSError('GitHub unavailable')), self.assertRaises(OSError):
            selection.EngineSelection.resolve('', UnconsultedCheckout())

    def test_malformed_commit_and_oversized_metadata_fail(self):
        for payload in ({'sha': 'main'}, {'sha': '0' * 40}, {'sha': None}):
            responses = [io.BytesIO(json.dumps(self.release).encode()),
                         io.BytesIO(json.dumps(payload).encode())]
            with self.subTest(payload=payload), patch('urllib.request.urlopen', side_effect=responses), self.assertRaises(ValueError):
                selection.EngineSelection.resolve('', UnconsultedCheckout())
        with patch('urllib.request.urlopen', return_value=io.BytesIO(b' ' * (1024 * 1024 + 1))), self.assertRaisesRegex(ValueError, 'bound'):
            selection.EngineSelection.resolve('', UnconsultedCheckout())

    def test_authenticated_api_requests_never_expose_token_in_outputs(self):
        def request(req, timeout):
            self.assertEqual(req.get_header('Authorization'), 'Bearer fixture-token')
            return self.request(req, timeout)
        with patch.dict(os.environ, {'GRAPHARCH_GITHUB_TOKEN': 'fixture-token'}), patch('urllib.request.urlopen', side_effect=request):
            chosen = selection.EngineSelection.resolve('', UnconsultedCheckout())
        self.assertNotIn('fixture-token', chosen.outputs())


class LatestWorkflow(unittest.TestCase):
    def test_shared_pages_install_the_moving_action_and_accept_scheduled_publish(self):
        workflow = (ROOT / '.github/workflows/publish-repository-pages.yml').read_text()
        self.assertIn('uses: EKGF/grapharch/.github/actions/grapharch@latest', workflow)
        condition = next(line for line in workflow.splitlines() if 'if: inputs.deploy' in line)
        self.assertIn("github.event_name == 'schedule'", condition)
        self.assertIn("github.event_name == 'workflow_dispatch'", condition)
        self.assertNotIn('pull_request', condition)
        self.assertIn('repository["default_branch"]', workflow)

    def test_family_pages_do_not_require_an_obsolete_release_pin(self):
        workflow = (ROOT / '.github/workflows/publish-family-pages.yml').read_text()
        self.assertIn('uses: EKGF/grapharch/.github/actions/grapharch@latest', workflow)
        self.assertNotIn('inputs.version', workflow)


class SourceBuild(unittest.TestCase):
    def test_source_build_requires_an_exact_clean_checkout(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            head = committed_checkout(root, '0.3.0')
            checkout = selection.ActionCheckout(root)
            chosen = selection.EngineSelection.resolve(head, checkout)
            self.assertEqual((chosen.kind, chosen.version, chosen.revision), ('source', '0.3.0', head))
            with self.assertRaisesRegex(ValueError, 'does not match source-revision'):
                selection.EngineSelection.resolve('a' * 40, checkout)
        for revision in ('main', '0' * 40):
            with self.subTest(revision=revision), self.assertRaises(ValueError):
                selection.EngineSelection.resolve(revision, UnconsultedCheckout())


class ActionStep(unittest.TestCase):
    def test_step_publishes_the_selected_engine_from_its_environment(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / 'Cargo.toml').write_text('[package]\nversion = "0.2.8"\n')
            outputs = root / 'outputs'
            environment = {
                'GITHUB_OUTPUT': str(outputs),
                'GRAPHARCH_SOURCE_REVISION': ''}
            with patch.dict(os.environ, environment), patch.object(selection.EngineSelection, 'resolve',
                    return_value=selection.EngineSelection('release', '0.2.99', RELEASE)):
                selection.main()
            self.assertEqual(outputs.read_text(),
                             f'kind=release\nversion=0.2.99\nrevision={RELEASE}\n')


    def test_checkout_is_the_repository_root_of_the_script_not_the_action_path(self):
        with patch.dict(os.environ, {'GITHUB_ACTION_PATH': str(ROOT / '.github/actions/grapharch')}):
            self.assertEqual(selection.ActionCheckout.from_environment().path, ROOT)


class ActionMetadata(unittest.TestCase):
    def steps(self):
        action = (ROOT / '.github/actions/grapharch/action.yml').read_text()
        body = action.split('\nruns:\n', 1)[1].split('\n  steps:\n', 1)[1]
        # Comment lines between steps belong to no step.
        body = re.sub(r'(?m)^ *#.*\n', '', body)
        return [step for step in re.split(r'(?m)^    - ', body) if step.strip()]

    def test_release_install_uses_the_fresh_selection_and_has_no_version_pin_input(self):
        action = (ROOT / '.github/actions/grapharch/action.yml').read_text()
        inputs = action.split('\noutputs:\n', 1)[0]
        self.assertNotIn('  version:', inputs)
        self.assertNotIn('  expected-revision:', inputs)
        select = next(step for step in self.steps() if step.startswith('id: select'))
        self.assertIn('GRAPHARCH_GITHUB_TOKEN: ${{ github.token }}', select)
        install = next(step for step in self.steps() if step.startswith('id: install'))
        self.assertIn('GRAPHARCH_VERSION: ${{ steps.select.outputs.version }}', install)
        self.assertIn('GRAPHARCH_EXPECTED_REVISION: ${{ steps.select.outputs.revision }}', install)

    def test_action_scripts_never_write_bytecode_into_the_identified_checkout(self):
        action = (ROOT / '.github/actions/grapharch/action.yml').read_text()
        invocations = re.findall(r'python[^\n]*\$GITHUB_ACTION_PATH', action)
        self.assertTrue(invocations)
        for invocation in invocations:
            self.assertTrue(invocation.startswith('python -B "'), invocation)

    def test_scripts_resolve_from_the_repository_root_and_the_action_is_not_a_listing(self):
        action = (ROOT / '.github/actions/grapharch/action.yml').read_text()
        self.assertFalse((ROOT / 'action.yml').exists())
        self.assertTrue(action.startswith('name: GraphArch\n'))
        self.assertNotIn('branding:', action)
        scripts = re.findall(r'\$GITHUB_ACTION_PATH/([^"]+)"', action)
        self.assertTrue(scripts)
        for script in scripts:
            self.assertTrue(script.startswith('../../../packaging/'), script)
            self.assertTrue((ROOT / '.github/actions/grapharch' / script).resolve().is_file(), script)


if __name__ == '__main__':
    unittest.main()
