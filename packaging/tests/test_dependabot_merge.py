"""Dependabot updates merge only after Rust CI passed for their exact head."""
from pathlib import Path
import unittest

ROOT = Path(__file__).resolve().parents[2]
WORKFLOW = ROOT / '.github/workflows/dependabot-auto-merge.yml'


class DependabotMerge(unittest.TestCase):
    def test_merges_only_after_a_successful_rust_ci_run(self):
        workflow = WORKFLOW.read_text(encoding='utf-8')
        # workflow_run may not trigger workflows in this organisation.
        self.assertNotIn('workflow_run', workflow)
        self.assertNotIn('--auto', workflow)
        self.assertIn('pull_request_target', workflow)
        self.assertIn("github.actor == 'dependabot[bot]'", workflow)
        self.assertIn("github.event.pull_request.user.login == 'dependabot[bot]'", workflow)
        self.assertIn('--workflow "Rust CI" --commit "$HEAD_SHA"', workflow)
        self.assertIn('--match-head-commit "$HEAD_SHA"', workflow)


    def test_never_checks_out_or_runs_pull_request_code(self):
        # pull_request_target runs with write permissions: only the gh API may
        # act on the pull request, never its code.
        workflow = WORKFLOW.read_text(encoding='utf-8')
        self.assertNotIn('actions/checkout', workflow)
        self.assertNotIn('ref: ${{ github.event.pull_request.head', workflow)
        for command in ('cargo ', 'python', 'npm ', 'pnpm ', 'make ', './'):
            self.assertNotIn(command, workflow, command)
        permissions = workflow.split('\npermissions:\n', 1)[1].split('\n\n', 1)[0]
        granted = sorted(line.strip() for line in permissions.splitlines()
                         if line.strip() and not line.strip().startswith('#'))
        self.assertEqual(granted, ['actions: read', 'contents: write', 'pull-requests: write'])


if __name__ == '__main__':
    unittest.main()
