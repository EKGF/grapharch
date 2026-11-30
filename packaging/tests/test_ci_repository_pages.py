"""Contract checks for the reusable repository publication workflow."""

import re
import unittest
from pathlib import Path


WORKFLOW = Path(__file__).resolve().parents[2] / ".github/workflows/publish-repository-pages.yml"


class RepositoryPagesWorkflowTests(unittest.TestCase):
    def job(self, workflow, name):
        match = re.search(
            rf"^  {re.escape(name)}:\n(.*?)(?=^  [\w-]+:\n|\Z)",
            workflow, re.MULTILINE | re.DOTALL,
        )
        self.assertIsNotNone(match, f"Missing {name} job")
        return match.group(1)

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
        build = self.job(workflow, "build")
        upload_paths = re.findall(r"^\s+path: (.+)$", build, re.MULTILINE)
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
        build = self.job(workflow, "build")
        deployment = self.job(workflow, "deploy")
        self.assertNotIn("id-token: write", build)
        self.assertNotIn("pages: write", build)
        self.assertIn("pages: write", deployment)
        self.assertIn("id-token: write", deployment)
        self.assertNotIn("actions/checkout", deployment)

    def test_verification_waits_for_this_public_build_and_deployment(self):
        workflow = WORKFLOW.read_text()
        verification = self.job(workflow, "verify")
        self.assertIn("needs: [build, deploy]", verification)
        self.assertIn("if: needs.build.outputs.publish == 'true'", verification)
        self.assertIn("permissions:\n      contents: read", verification)
        self.assertIn("timeout-minutes:", verification)
        for privileged in ("pages: write", "id-token: write", "contents: write"):
            self.assertNotIn(privileged, verification)
        for checkout_or_token in ("actions/checkout", "github.token", "secrets.", "GH_TOKEN:"):
            self.assertNotIn(checkout_or_token, verification)

    def test_verification_downloads_only_its_own_integrity_checked_artifact(self):
        verification = self.job(WORKFLOW.read_text(), "verify")
        downloader = verification.split("      - name: Verify the published website", 1)[0]
        self.assertRegex(
            downloader,
            r"uses: actions/download-artifact@[0-9a-f]{40}(?:[ \t]+#[^\n]*)?\n",
        )
        self.assertIn("name: grapharch-website", downloader)
        self.assertIn("path: ${{ runner.temp }}/grapharch-expected", downloader)
        self.assertIn("digest-mismatch: error", downloader)
        self.assertNotRegex(
            downloader, r"(?m)^\s+(?:github-token|token|run-id|repository):",
        )

    def test_verifier_uses_the_deployment_url_and_workflow_source_context(self):
        verification = self.job(WORKFLOW.read_text(), "verify")
        self.assertIn("id: verification", verification)
        self.assertIn("shell: python", verification)
        for context in (
            "EXPECTED_SITE: ${{ runner.temp }}/grapharch-expected",
            "PAGES_URL: ${{ needs.deploy.outputs.page-url }}",
            "EXPECTED_REPOSITORY: ${{ github.repository }}",
            "EXPECTED_REVISION: ${{ github.sha }}",
        ):
            self.assertIn(context, verification)

    def test_reusable_page_url_is_exposed_only_after_verification(self):
        workflow = WORKFLOW.read_text()
        header = workflow.split("\njobs:\n", 1)[0]
        self.assertIn("value: ${{ jobs.verify.outputs.page-url }}", header)
        self.assertNotIn("value: ${{ jobs.deploy.outputs.page-url }}", header)
        verification = self.job(workflow, "verify")
        self.assertIn("page-url: ${{ steps.verification.outputs.page-url }}", verification)
        entrypoint = verification.split("if __name__ == '__main__':", 1)[1]
        self.assertLess(
            entrypoint.index("count = verify_publication("),
            entrypoint.index("output.write(f'page-url="),
        )
