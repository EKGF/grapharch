import contextlib
import importlib.util
import io
import os
import subprocess
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

spec = importlib.util.spec_from_file_location(
    "build_action", Path(__file__).parents[1] / "build_action.py"
)
build_action = importlib.util.module_from_spec(spec)
spec.loader.exec_module(build_action)


class BuildActionTest(unittest.TestCase):
    def build_environment(self, root, **inputs):
        environment = {
            "GRAPHARCH_MODE": "build",
            "GRAPHARCH_BINARY": "/tools with spaces/grapharch",
            "GRAPHARCH_SOURCE": "my docs",
            "GRAPHARCH_OUTPUT": str(root / "out"),
            "GITHUB_OUTPUT": str(root / "outputs"),
        }
        environment.update({f"GRAPHARCH_{name}": value for name, value in inputs.items()})
        return environment

    def graph(self, path, outputs):
        path.parent.mkdir(parents=True, exist_ok=True)
        term = "https://ekgf.org/ontology/grapharch#"
        path.write_text("".join(
            f"<urn:grapharch:output:{address}> <{term}outputKind> <{term}{kind}> <urn:g> .\n"
            f"<urn:grapharch:output:{address}> <{term}outputKind> <{term}InferredOutput> <urn:g> .\n"
            f'<urn:grapharch:output:{address}> <{term}outputPath> "{address}" <urn:g> .\n'
            for address, kind in outputs
        ))

    def run_build(self, root, **inputs):
        completed = subprocess.CompletedProcess([], 0)
        with (
            patch.dict(os.environ, self.build_environment(root, **inputs)),
            patch.object(build_action.subprocess, "run", return_value=completed) as run,
        ):
            self.assertEqual(build_action.main(), 0)
        return run.call_args.args[0], (root / "outputs").read_text()

    def token_of_build(self, **variables):
        """The GITHUB_TOKEN that the build gets, or None, and what is printed."""
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            environment = {**self.build_environment(root), **variables}
            failed = subprocess.CompletedProcess([], 3)
            printed = io.StringIO()
            with (
                patch.dict(os.environ, environment, clear=True),
                patch.object(build_action.subprocess, "run", return_value=failed) as run,
                contextlib.redirect_stdout(printed),
                contextlib.redirect_stderr(printed),
            ):
                self.assertEqual(build_action.main(), 3)
                self.assertEqual(os.environ.get("GITHUB_TOKEN"), variables.get("GITHUB_TOKEN"))
            self.assertNotIn("fixture", printed.getvalue())
            self.assertNotIn("fixture", " ".join(run.call_args.args[0]))
            passed = run.call_args.kwargs["env"]
            self.assertNotIn("GRAPHARCH_GITHUB_TOKEN", passed)
            self.assertNotIn("GRAPHARCH_REPOSITORY_VISIBILITY", passed)
            self.assertEqual(passed["GRAPHARCH_SOURCE"], "my docs")
            return passed.get("GITHUB_TOKEN"), printed.getvalue()

    def test_the_build_gets_the_token_of_the_workflow_else_that_of_the_action(self):
        action = {
            "GRAPHARCH_GITHUB_TOKEN": "fixture-action",
            "GRAPHARCH_REPOSITORY_VISIBILITY": "public",
        }
        for variables, expected in [
            (action, "fixture-action"),
            ({**action, "GITHUB_TOKEN": "fixture-workflow"}, "fixture-workflow"),
            ({**action, "GITHUB_TOKEN": ""}, ""),
            ({**action, "GRAPHARCH_GITHUB_TOKEN": ""}, None),
            ({}, None),
        ]:
            with self.subTest(variables=variables):
                self.assertEqual(self.token_of_build(**variables), (expected, ""))

    def test_only_a_public_repository_gets_the_token_of_the_action(self):
        for visibility, named in [
            ("private", "this private repository."),
            ("internal", "this internal repository."),
            ("", "whose visibility is not known."),
            ("Public\n::error::", "whose visibility is not known."),
        ]:
            variables = {
                "GRAPHARCH_GITHUB_TOKEN": "fixture-action",
                "GRAPHARCH_REPOSITORY_VISIBILITY": visibility,
            }
            with self.subTest(visibility=visibility):
                token, printed = self.token_of_build(**variables)
                self.assertIsNone(token)
                self.assertEqual(printed.count("\n"), 1)
                self.assertIn("no menu of repository families", printed)
                self.assertIn(named, printed)
                self.assertIn("set GITHUB_TOKEN in the env of this step", printed)
                variables["GITHUB_TOKEN"] = "fixture-workflow"
                self.assertEqual(self.token_of_build(**variables), ("fixture-workflow", ""))

    def test_the_action_gives_its_token_to_the_steps_that_use_it_only(self):
        action = Path(__file__).parents[2] / ".github/actions/grapharch/action.yml"
        steps = action.read_text().split("\n  steps:\n", 1)[1].split("\n    - ")
        self.assertEqual(
            [step.splitlines()[0] for step in steps if "github.token" in step],
            ["id: select", "name: Find the public address of the website", "id: build"],
        )
        self.assertIn(
            "GRAPHARCH_REPOSITORY_VISIBILITY: ${{ github.event.repository.visibility }}\n",
            next(step for step in steps if step.startswith("id: build")),
        )
        self.assertNotIn("permissions:", action.read_text())

    def test_build_mode_reads_the_outputs_from_the_documentation_graph(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary).resolve()
            output = root / "out"
            (output / "site/spec").mkdir(parents=True)
            for name in ["index.html", "docs.pdf", "spec/spec.pdf"]:
                (output / "site" / name).write_text("content")
            self.graph(output / "documentation.nq", [
                ("site/", "WebsiteOutput"), ("site/docs.pdf", "PdfOutput"),
                ("site/spec/", "SpecificationOutput"), ("site/spec/spec.pdf", "PdfOutput"),
            ])
            command, outputs = self.run_build(root, TARGET="urn:example:site")
            self.assertEqual(command, [
                "/tools with spaces/grapharch", "build", "my docs", "--target", "urn:example:site",
                "--output", str(output),
            ])
            self.assertEqual(outputs, (
                f"publication-path={output / 'site'}\npdf-path={output / 'site/docs.pdf'}\n"
                f"kg-path={output / 'documentation.nq'}\n"
            ))

    def test_build_mode_names_the_graph_of_the_website_among_several(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary).resolve()
            output = root / "out"
            (output / "site").mkdir(parents=True)
            (output / "site/index.html").write_text("content")
            self.graph(output / "documentation.pdf.nq", [("pdf/a.pdf", "PdfOutput")])
            self.graph(output / "documentation.site.nq", [("site/", "WebsiteOutput")])
            _, outputs = self.run_build(root)
            self.assertIn("pdf-path=\n", outputs)
            self.assertIn(f"kg-path={output / 'documentation.site.nq'}\n", outputs)

    def test_build_mode_names_the_website_around_a_version_and_a_preview(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary).resolve()
            output = root / "out"
            (output / "site").mkdir(parents=True)
            (output / "site/index.html").write_text("content")
            # A version and a pull request preview, each with its own website.
            self.graph(output / "documentation.nq", [
                ("site/spec/develop/website/", "WebsiteOutput"),
                ("site/", "WebsiteOutput"),
                ("site/spec/pr-7/website/", "WebsiteOutput"),
            ])
            _, outputs = self.run_build(root)
            self.assertIn(f"publication-path={output / 'site'}\n", outputs)

    def test_build_mode_needs_one_website_to_name(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            self.graph(root / "out/documentation.nq", [
                ("site/", "WebsiteOutput"), ("site-2/", "WebsiteOutput"),
            ])
            with self.assertRaisesRegex(ValueError, "published 2 .*target"):
                self.run_build(root)

    def test_build_mode_needs_one_publication_to_name(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            self.graph(root / "out/documentation.nq", [
                ("a/", "SpecificationOutput"), ("b/", "FamilyOutput"),
            ])
            with self.assertRaisesRegex(ValueError, "published 2 .*target"):
                self.run_build(root)

    def test_the_action_builds_unless_it_is_told_to_install_only(self):
        action = Path(__file__).parents[2] / ".github/actions/grapharch/action.yml"
        inputs = action.read_text().split("\noutputs:\n", 1)[0]
        self.assertIn("    default: build\n", inputs.split("\n  mode:\n", 1)[1])
        for removed in ["source-kind", "definitions", "project", "edition"]:
            self.assertNotIn(f"\n  {removed}:\n", inputs)

    def test_a_failed_build_keeps_its_status_and_names_no_output(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            failed = subprocess.CompletedProcess([], 37)
            with (
                patch.dict(os.environ, self.build_environment(root)),
                patch.object(build_action.subprocess, "run", return_value=failed) as run,
            ):
                self.assertEqual(build_action.main(), 37)
            self.assertEqual(run.call_count, 1)
            self.assertFalse((root / "outputs").exists())

    def test_install_mode_does_not_run_another_command(self):
        with (
            patch.dict(os.environ, {"GRAPHARCH_MODE": "install"}),
            patch.object(build_action.subprocess, "run") as run,
        ):
            self.assertEqual(build_action.main(), 0)
            run.assert_not_called()

    def test_missing_inputs_and_unknown_modes_fail_before_execution(self):
        for name, value in [
            ("MODE", "build-family"), ("MODE", ""), ("SOURCE", ""), ("OUTPUT", "a\nb"),
        ]:
            environment = self.build_environment(Path("/w"), **{name: value})
            with (
                self.subTest(name=name, value=value),
                patch.dict(os.environ, environment),
                patch.object(build_action.subprocess, "run") as run,
                self.assertRaises(ValueError),
            ):
                build_action.main()
            run.assert_not_called()

    def test_the_outputs_must_exist_under_the_output_root(self):
        for path, reason in [("../", "output root"), ("site/", "index.html")]:
            with self.subTest(path=path), tempfile.TemporaryDirectory() as temporary:
                root = Path(temporary)
                self.graph(root / "out/documentation.nq", [(path, "WebsiteOutput")])
                with self.assertRaisesRegex(ValueError, reason):
                    self.run_build(root)
                self.assertFalse((root / "outputs").exists())
