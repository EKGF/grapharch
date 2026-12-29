"""Candidate source must have one Linux compiler owner and safe deployment."""
from pathlib import Path
import unittest
import re
import sys

ROOT = Path(__file__).resolve().parents[2]


def job_block(workflow, job):
    block = workflow.split('\n  ' + job + ':', 1)[1]
    return re.split(r'\n  [a-z][a-z-]*:', block, maxsplit=1)[0]


class CandidateWorkflows(unittest.TestCase):
    def test_release_workflows_read_text_as_utf8_on_windows_runners(self):
        # Python on Windows decodes text with the locale codec; release metadata is UTF-8.
        for name in ('distribute', 'automatic-release'):
            workflow = (ROOT / f'.github/workflows/{name}.yml').read_text(encoding='utf-8')
            self.assertRegex(workflow, r"(?m)^env:\n(?:  .*\n)*?  PYTHONUTF8: '1'\n", name)


    def test_only_candidate_workflow_automatically_builds_source(self):
        for name in ('pages', 'sparql-integration'):
            workflow = (ROOT / f'.github/workflows/{name}.yml').read_text()
            self.assertNotIn('\n  push:', workflow, name)
            self.assertNotIn('\n  pull_request:', workflow, name)
            self.assertNotIn('cargo ', workflow, name)
            self.assertIn('uses: ./.github/workflows/rust-ci.yml', workflow)
        workflow = (ROOT / '.github/workflows/rust-ci.yml').read_text()
        self.assertEqual(workflow.count('packaging/ci_candidate.py build'), 1)
        self.assertNotIn('cargo run', workflow)
        self.assertIn('\'["windows-latest", "macos-latest"]\'', job_block(workflow, 'desktop'))
        self.assertIn('GRAPHARCH_CI_GROUP:', workflow)
        self.assertIn("--group docs", workflow)
        self.assertIn('GRAPHARCH_CI_SPLIT_DOCS', workflow)
        self.assertIn('GRAPHARCH_CI_ARCHIVE_SMOKE', workflow)
        self.assertIn('test_ci_transport.py', workflow)
        self.assertIn('Verify portable release dependency graphs', workflow)
        self.assertIn('python3 -B packaging/check_release_dependencies.py', workflow)
        for job in ('compile', 'linux-tests', 'docs'):
            block = workflow.split('\n  ' + job + ':', 1)[1]
            # Stop at the next job, not at nested YAML fields.
            block = re.split(r'\n  [a-z][a-z-]*:', block, maxsplit=1)[0]
            self.assertIn('    permissions:\n      contents: read', block)
            self.assertNotIn('pages: write', block)
        consumer = (ROOT / '.github/actions/setup-ci-consumer/action.yml').read_text()
        self.assertNotIn('cargo build', consumer)
        self.assertIn('fingerprint', consumer)
        self.assertIn("cache: 'false'", consumer)
        self.assertIn("github.event_name != 'pull_request'", workflow)
        self.assertIn("github.ref == 'refs/heads/main'", workflow)

    def test_lint_runs_once_on_linux_and_desktop_runs_the_platform_suite(self):
        workflow = (ROOT / '.github/workflows/rust-ci.yml').read_text()
        desktop = job_block(workflow, 'desktop')
        self.assertNotIn('cargo clippy', desktop)
        self.assertNotIn('cargo test', desktop)
        self.assertIn('uses: ./.github/actions/setup-nextest', desktop)
        self.assertIn('python3 -B packaging/ci_platform_tests.py', desktop)
        self.assertIn('cargo clippy', job_block(workflow, 'compile'))

    def test_release_requires_every_sharded_and_platform_job(self):
        sys.path.insert(0, str(ROOT / 'packaging'))
        from auto_release import REQUIRED_JOBS
        workflow = (ROOT / '.github/workflows/rust-ci.yml').read_text()
        self.assertIn('name: Linux source tests (${{ matrix.shard }})', workflow)
        self.assertIn('name: Platform tests (${{ matrix.os }})', workflow)
        for shard in ('1/3', '2/3', '3/3'):
            self.assertIn(f'Linux source tests ({shard})', REQUIRED_JOBS)
        for os in ('windows-latest', 'macos-latest'):
            self.assertIn(f'Platform tests ({os})', REQUIRED_JOBS)
        self.assertFalse({name for name in REQUIRED_JOBS if 'Format, Lint' in name})

    def test_a_pull_request_takes_a_mac_only_after_linux_passed(self):
        sys.path.insert(0, str(ROOT / 'packaging'))
        from auto_release import REQUIRED_JOBS
        workflow = (ROOT / '.github/workflows/rust-ci.yml').read_text()
        self.assertIn("""github.event_name == 'pull_request' && '["windows-latest"]' ||""",
                      job_block(workflow, 'desktop'))
        macos = job_block(workflow, 'desktop-macos')
        self.assertIn('needs: [scope, compile, linux-tests]\n', macos)
        self.assertIn("if: github.event_name == 'pull_request' && needs.scope.outputs.desktop == 'true'\n",
                      macos)
        self.assertNotRegex(macos, r'always\(\)|cancelled\(\)')
        # On main this job is skipped, and must not pass for the one that ran.
        self.assertNotIn(re.search(r'\n    name: (.+)', macos).group(1), REQUIRED_JOBS)

    def test_linux_source_tests_are_sharded(self):
        workflow = (ROOT / '.github/workflows/rust-ci.yml').read_text()
        linux = job_block(workflow, 'linux-tests')
        self.assertIn('\'["1/3", "2/3", "3/3"]\'', linux)
        self.assertIn('\'["1/1"]\'', linux)
        self.assertIn('--partition "hash:${{ matrix.shard }}"', linux)

    def test_the_newest_commits_of_showcases_are_checked_nightly_and_block_nothing(self):
        workflow = (ROOT / '.github/workflows/rust-ci.yml').read_text()
        block = job_block(workflow, 'newest-showcases')
        self.assertIn("if: github.event_name == 'schedule' &&", block)
        self.assertIn('--group newest-showcases', block)
        self.assertEqual(workflow.count('--group newest-showcases'), 1)
        for needed in re.findall(r'\n    needs: (.*)', workflow):
            self.assertNotIn('newest-showcases', needed)

    def test_docs_schedule_cannot_cancel_full_candidate_checks(self):
        workflow = (ROOT / '.github/workflows/rust-ci.yml').read_text()
        self.assertIn("inputs.scope || 'candidate'", workflow.split('jobs:', 1)[0])

    def test_release_identity_is_explicitly_forwarded_into_native_containers(self):
        workflow=(ROOT / '.github/workflows/distribute.yml').read_text()
        self.assertIn('GRAPHARCH_BUILD_REVISION: ${{ needs.metadata.outputs.revision }}', workflow)
        self.assertIn('GRAPHARCH_BUILD_RELEASE_VERSION: ${{ needs.metadata.outputs.version }}', workflow)
        self.assertIn('docker-options: --env GRAPHARCH_BUILD_REVISION --env GRAPHARCH_BUILD_RELEASE_VERSION',workflow)

    def test_release_still_extracts_one_native_binary_per_target(self):
        workflow = (ROOT / '.github/workflows/distribute.yml').read_text()
        self.assertEqual(workflow.count('command: build'), 1)
        self.assertIn('--release --locked --bindings bin', workflow)
        self.assertIn('Create standalone and npm artifacts from the wheel', workflow)
        self.assertNotIn('cargo build', workflow)
