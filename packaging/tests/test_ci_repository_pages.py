"""Contract checks for the reusable repository publication workflow."""

import re
import unittest
from pathlib import Path


WORKFLOW = Path(__file__).resolve().parents[2] / ".github/workflows/publish-repository-pages.yml"


class RepositoryPagesWorkflowTests(unittest.TestCase):
    def test_installer_uses_a_release_with_repository_sections(self):
        workflow = WORKFLOW.read_text()
        pin = re.search(
            r"uses: EKGF/grapharch@[0-9a-f]{40} # v(\d+)\.(\d+)\.(\d+)$",
            workflow,
            re.MULTILINE,
        )
        self.assertIsNotNone(pin)
        self.assertGreaterEqual(tuple(map(int, pin.groups())), (0, 2, 41))

    def test_build_checks_out_event_revision_and_uploads_only_the_site(self):
        workflow = WORKFLOW.read_text()
        self.assertIn("ref: ${{ github.sha }}", workflow)
        self.assertIn("persist-credentials: false", workflow)
        self.assertIn("grapharch-build.json", workflow)
        self.assertIn('["git", "rev-parse", "--verify", "HEAD"]', workflow)
        upload_paths = re.findall(r"^\s+path: (.+)$", workflow, re.MULTILINE)
        self.assertEqual(upload_paths, ["${{ runner.temp }}/grapharch-output/site"] * 2)
        self.assertIn('if-no-files-found: error', workflow)

    def test_pages_uses_an_explicitly_public_default_branch_event(self):
        workflow = WORKFLOW.read_text()
        self.assertRegex(workflow, r"(?m)^      deploy:\n(?:        .+\n)*        default: false$")
        self.assertIn('["gh", "api", "repos/" + os.environ["GITHUB_REPOSITORY"]]', workflow)
        self.assertIn('repository["visibility"] == "public"', workflow)
        self.assertIn('repository["default_branch"]', workflow)
        self.assertIn("github.event_name == 'push' || github.event_name == 'workflow_dispatch'", workflow)
        self.assertIn("if: needs.build.outputs.publish == 'true'", workflow)
        build, deployment = workflow.split("\n  deploy:\n", 1)
        self.assertNotIn("id-token: write", build)
        self.assertNotIn("pages: write", build)
        self.assertIn("pages: write", deployment)
        self.assertIn("id-token: write", deployment)
        self.assertNotIn("actions/checkout", deployment)
