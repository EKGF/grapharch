"""Contract checks for the reusable repository publication workflow."""

import json
import os
import re
import tempfile
import textwrap
import unittest
from pathlib import Path
from unittest import mock


WORKFLOW = Path(__file__).resolve().parents[2] / ".github/workflows/publish-repository-pages.yml"


class RepositoryPagesWorkflowTests(unittest.TestCase):
    def job(self, workflow, name):
        match = re.search(
            rf"^  {re.escape(name)}:\n(.*?)(?=^  [\w-]+:\n|\Z)",
            workflow, re.MULTILINE | re.DOTALL,
        )
        self.assertIsNotNone(match, f"Missing {name} job")
        return match.group(1)

    def test_installer_follows_the_latest_action_and_generator(self):
        workflow = WORKFLOW.read_text()
        self.assertIn('uses: EKGF/grapharch/.github/actions/grapharch@latest', workflow)
        self.assertNotRegex(workflow, r'uses: EKGF/grapharch@[0-9a-f]{40}')

    def test_newer_documentation_runs_cancel_older_runs_for_the_same_ref(self):
        header = WORKFLOW.read_text().split("\njobs:\n", 1)[0]
        self.assertIn("group: grapharch-repository-pages-${{ github.ref }}", header)
        self.assertIn("cancel-in-progress: true", header)

    def test_shared_action_exposes_the_publication_contract(self):
        shared = (WORKFLOW.parents[1] / "actions/grapharch/action.yml").read_text()
        outputs = shared.split("outputs:\n", 1)[1].split("runs:\n", 1)[0]
        for name in ("publication-path", "pdf-path", "kg-path"):
            self.assertIn(f"{name}:\n    value: ${{{{ steps.build.outputs.{name} }}}}", outputs)

    def test_latest_ref_only_advances_from_main_without_force(self):
        workflow = (WORKFLOW.parent / "advance-latest-action.yml").read_text()
        self.assertIn("branches: [main]", workflow)
        self.assertIn("if: github.ref == 'refs/heads/main'", workflow)
        self.assertIn("ref: refs/heads/main", workflow)
        self.assertIn("fetch-depth: 0", workflow)
        self.assertIn("run: git push origin HEAD:refs/heads/latest", workflow)
        self.assertNotIn("--force", workflow)

    def test_build_checks_out_event_revision_and_uploads_only_the_site(self):
        workflow = WORKFLOW.read_text()
        self.assertIn("ref: ${{ github.sha }}", workflow)
        self.assertIn("persist-credentials: false", workflow)
        self.assertIn("grapharch-build.json", workflow)
        self.assertIn('["git", "rev-parse", "--verify", "HEAD"]', workflow)
        build = self.job(workflow, "build")
        upload_paths = re.findall(r"uses: actions/upload-\S+\n(?:.*\n)*?\s+path: (.+)$", build, re.MULTILINE)
        self.assertEqual(upload_paths, ["${{ runner.temp }}/grapharch-output/site"] * 2)
        self.assertIn('if-no-files-found: error', workflow)

    def test_repository_build_uses_default_collector_network_policy(self):
        build = self.job(WORKFLOW.read_text(), "build")
        self.assertNotIn('"--offline"', build)

    def build_command(self, families):
        """The GraphArch command of a build, with or without a families artifact."""
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            site = root / "grapharch-output/site"
            site.mkdir(parents=True)
            (site / "index.html").touch()
            environment = {
                "GITHUB_WORKSPACE": str(root), "RUNNER_TEMP": str(root), "GITHUB_SHA": "a" * 40,
                "GITHUB_REPOSITORY": "o/r", "GRAPHARCH": "grapharch", "GRAPHARCH_SOURCE": ".",
                "GRAPHARCH_SITE_URL": "", "GRAPHARCH_VERSION": "1", "GRAPHARCH_REVISION": "b" * 40,
                "GRAPHARCH_FAMILIES": families,
            }
            with mock.patch.dict(os.environ, environment), mock.patch(
                "subprocess.check_output", return_value="a" * 40,
            ), mock.patch("subprocess.run") as run:
                exec(self.program("site"), {"__name__": "__main__"})
            return run.call_args.args[0]

    def test_a_families_artifact_replaces_the_question_to_the_forge(self):
        workflow = WORKFLOW.read_text()
        self.assertRegex(workflow, r'(?m)^      families-artifact:\n(?:        .+\n)*        default: ""$')
        build = self.job(workflow, "build")
        download = build.split("- name: Download the repository families\n", 1)[1].split("      - name:", 1)[0]
        self.assertIn("inputs.families-artifact != ''", download)
        self.assertIn("name: ${{ inputs.families-artifact }}", download)
        self.assertIn("path: ${{ runner.temp }}/grapharch-families", download)
        self.assertIn(
            "GRAPHARCH_FAMILIES: ${{ inputs.families-artifact != '' "
            "&& format('{0}/grapharch-families', runner.temp) || '' }}", build)
        command = self.build_command("/families")
        self.assertEqual(command[command.index("--families-checkout") + 1], "/families")
        self.assertLess(command.index("--families-checkout"), command.index("--"))
        self.assertNotIn("--families-checkout", self.build_command(""))

    def test_public_build_uses_the_configured_pages_url(self):
        build = self.job(WORKFLOW.read_text(), "build")
        self.assertIn('repository["url"] + "/pages"', build)
        self.assertIn('pages["html_url"]', build)
        self.assertIn("GRAPHARCH_SITE_URL: ${{ steps.destination.outputs.site-url }}", build)
        self.assertIn('command.extend(["--site-url", site_url])', build)

    def test_pages_uses_an_explicitly_public_default_branch_event(self):
        workflow = WORKFLOW.read_text()
        self.assertRegex(workflow, r"(?m)^      deploy:\n(?:        .+\n)*        default: false$")
        self.assertIn('["gh", "api", "repos/" + os.environ["GITHUB_REPOSITORY"]]', workflow)
        self.assertIn('repository["default_branch"]', workflow)
        self.assertIn("github.event_name == 'push' || github.event_name == 'schedule' || github.event_name == 'workflow_dispatch'", workflow)
        self.assertIn("if: needs.build.outputs.publish == 'true'", workflow)
        build = self.job(workflow, "build")
        deployment = self.job(workflow, "deploy")
        self.assertNotIn("id-token: write", build)
        self.assertNotIn("pages: write", build)
        self.assertIn("pages: write", deployment)
        self.assertIn("id-token: write", deployment)
        self.assertNotIn("actions/checkout", deployment)

    def program(self, step):
        """The Python program of the workflow step with this id."""
        body = WORKFLOW.read_text().split(f"        id: {step}\n", 1)[1].split("        run: |\n", 1)[1]
        lines = []
        for line in body.splitlines():
            if line.strip() and not line.startswith(" " * 10):
                break
            lines.append(line)
        return textwrap.dedent("\n".join(lines))

    def destination(self, visibility, public, ref="refs/heads/main"):
        """The outputs of the destination check for one repository and its Pages site."""
        answers = [
            {"visibility": visibility, "default_branch": "main", "url": "https://api.example/r"},
            {"public": public, "build_type": "workflow", "html_url": "https://pages.example"},
        ]
        with tempfile.TemporaryDirectory() as directory:
            output = Path(directory) / "output"
            output.touch()
            environment = {"GITHUB_REPOSITORY": "o/r", "GITHUB_REF": ref, "GITHUB_OUTPUT": str(output)}
            with mock.patch.dict(os.environ, environment), mock.patch(
                "subprocess.check_output", side_effect=[json.dumps(a) for a in answers],
            ):
                exec(self.program("destination"), {"__name__": "__main__"})
            return dict(line.split("=", 1) for line in output.read_text().splitlines())

    def test_a_site_must_be_as_private_as_its_repository(self):
        site = {"publish": "true", "site-url": "https://pages.example/"}
        self.assertEqual(self.destination("public", True), site | {"private": "false"})
        for visibility in ("private", "internal"):
            self.assertEqual(self.destination(visibility, False), site | {"private": "true"})
            for public in (True, None):
                with self.assertRaisesRegex(ValueError, "must be private"):
                    self.destination(visibility, public)
        with self.assertRaisesRegex(ValueError, "must be public"):
            self.destination("public", False)
        self.assertEqual(self.destination("private", True, "refs/heads/topic"), {})

    def test_a_private_site_must_ask_anonymous_readers_to_log_in(self):
        private = self.job(WORKFLOW.read_text(), "verify-private")
        self.assertIn("needs.build.outputs.private == 'true'", private)
        self.assertIn("permissions: {}", private)
        self.assertNotIn("download-artifact", private)
        namespace = {"__name__": "under_test"}
        exec(self.program("privacy"), namespace)
        asks = namespace["asks_for_login"]
        self.assertTrue(asks(302, "https://github.com/pages/auth?nonce=1&page_id=2"))
        for status, location in (
            (200, None), (404, None), (302, None), (301, "https://pages.example/"),
            (302, "https://github.com.example/pages/auth"), (200, "https://github.com/pages/auth"),
        ):
            self.assertFalse(asks(status, location))

    def test_verification_waits_for_this_public_build_and_deployment(self):
        workflow = WORKFLOW.read_text()
        verification = self.job(workflow, "verify")
        self.assertIn("needs: [build, deploy]", verification)
        self.assertIn("if: needs.build.outputs.publish == 'true' && needs.build.outputs.private != 'true'",
                      verification)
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
            "PAGES_URL: ${{ needs.build.outputs.site-url }}",
            "EXPECTED_REPOSITORY: ${{ github.repository }}",
            "EXPECTED_REVISION: ${{ github.sha }}",
        ):
            self.assertIn(context, verification)

    def test_reusable_page_url_is_exposed_only_after_verification(self):
        workflow = WORKFLOW.read_text()
        header = workflow.split("\njobs:\n", 1)[0]
        self.assertIn("value: ${{ jobs.verify.outputs.page-url || jobs.verify-private.outputs.page-url }}", header)
        self.assertNotIn("value: ${{ jobs.deploy.outputs.page-url }}", header)
        verification = self.job(workflow, "verify")
        self.assertIn("page-url: ${{ steps.verification.outputs.page-url }}", verification)
        entrypoint = verification.split("if __name__ == '__main__':", 1)[1]
        self.assertLess(
            entrypoint.index("count = verify_publication("),
            entrypoint.index("output.write(f'page-url="),
        )
