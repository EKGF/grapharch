"""Dependabot updates merge only after Rust CI passed for their exact head."""
from pathlib import Path
import unittest

ROOT = Path(__file__).resolve().parents[2]
WORKFLOW = ROOT / '.github/workflows/dependabot-auto-merge.yml'


class DependabotMerge(unittest.TestCase):
    def test_merges_only_after_a_successful_rust_ci_run(self):
        workflow = WORKFLOW.read_text(encoding='utf-8')
        self.assertNotIn('pull_request_target', workflow)
        self.assertNotIn('--auto', workflow)
        self.assertIn("workflows: ['Rust CI']", workflow)
        self.assertIn("github.event.workflow_run.conclusion == 'success'", workflow)
        self.assertIn("github.event.workflow_run.event == 'pull_request'", workflow)
        self.assertIn("github.event.workflow_run.actor.login == 'dependabot[bot]'", workflow)
        self.assertIn('--match-head-commit "$HEAD_SHA"', workflow)


if __name__ == '__main__':
    unittest.main()
