import contextlib
import importlib.util
import io
import json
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
    def environment(self, root):
        return {
            "GRAPHARCH_MODE": "build-family",
            "GRAPHARCH_BINARY": "/tools with spaces/grapharch",
            "GRAPHARCH_SOURCE": "sources with spaces",
            "GRAPHARCH_SOURCE_KIND": "directory",
            "GRAPHARCH_DEFINITIONS": "project definitions.ttl",
            "GRAPHARCH_PROJECT": "urn:example:project",
            "GRAPHARCH_TARGET": "urn:example:spec",
            "GRAPHARCH_OUTPUT": str(root / "build/my docs"),
            "GITHUB_OUTPUT": str(root / "outputs"),
        }

    def test_build_uses_argument_array_and_structured_report(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            output = root / "build/my docs"
            publication = output / "site"
            publication.mkdir(parents=True)
            (publication / "index.html").write_text("<html></html>")
            (output / "spec.pdf").write_bytes(b"%PDF")
            (output / "documentation.nq").write_text("")
            report = {
                "schema_version": 1,
                "publication_path": str(publication),
                "pdf_path": str(output / "spec.pdf"),
                "kg_path": str(output / "documentation.nq"),
            }
            result = subprocess.CompletedProcess([], 0, json.dumps(report))
            with (
                patch.dict(os.environ, self.environment(root)),
                patch.object(
                    build_action.subprocess, "run", return_value=result
                ) as run,
            ):
                self.assertEqual(build_action.main(), 0)
            command = run.call_args.args[0]
            self.assertEqual(
                command,
                [
                    "/tools with spaces/grapharch",
                    "publication",
                    "build-family",
                    "--source",
                    "sources with spaces",
                    "--definitions",
                    "project definitions.ttl",
                    "--project",
                    "urn:example:project",
                    "--target",
                    "urn:example:spec",
                    "--output-root",
                    str(output),
                    "--json",
                ],
            )
            self.assertEqual(
                (root / "outputs").read_text(),
                f"publication-path={publication.resolve()}\npdf-path={(output / 'spec.pdf').resolve()}\nkg-path={(output / 'documentation.nq').resolve()}\n",
            )

    def build_environment(self, root, **inputs):
        environment = {
            "GRAPHARCH_MODE": "build",
            "GRAPHARCH_BINARY": "/tools/grapharch",
            "GRAPHARCH_SOURCE": "my docs",
            "GRAPHARCH_SOURCE_KIND": "checkout",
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

    def token_of_build(self, mode, **variables):
        """The GITHUB_TOKEN that the build gets, or None, and what is printed."""
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            environment = {**self.environment(root), "GRAPHARCH_MODE": mode, **variables}
            if mode == "build":
                for name in ["DEFINITIONS", "PROJECT", "TARGET"]:
                    del environment[f"GRAPHARCH_{name}"]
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
            self.assertEqual(passed["GRAPHARCH_SOURCE"], "sources with spaces")
            return passed.get("GITHUB_TOKEN"), printed.getvalue()

    def test_the_build_gets_the_token_of_the_workflow_else_that_of_the_action(self):
        action = {
            "GRAPHARCH_GITHUB_TOKEN": "fixture-action",
            "GRAPHARCH_REPOSITORY_VISIBILITY": "public",
        }
        for mode in ["build", "build-family"]:
            for variables, expected in [
                (action, "fixture-action"),
                ({**action, "GITHUB_TOKEN": "fixture-workflow"}, "fixture-workflow"),
                ({**action, "GITHUB_TOKEN": ""}, ""),
                ({**action, "GRAPHARCH_GITHUB_TOKEN": ""}, None),
                ({}, None),
            ]:
                with self.subTest(mode=mode, variables=variables):
                    self.assertEqual(self.token_of_build(mode, **variables), (expected, ""))

    def test_only_a_public_repository_gets_the_token_of_the_action(self):
        for visibility, named in [
            ("private", "this private repository."),
            ("internal", "this internal repository."),
            ("", "whose visibility is not known."),
            ("Public\n::error::", "whose visibility is not known."),
        ]:
            for mode in ["build", "build-family"]:
                variables = {
                    "GRAPHARCH_GITHUB_TOKEN": "fixture-action",
                    "GRAPHARCH_REPOSITORY_VISIBILITY": visibility,
                }
                with self.subTest(mode=mode, visibility=visibility):
                    token, printed = self.token_of_build(mode, **variables)
                    self.assertIsNone(token)
                    self.assertEqual(printed.count("\n"), 1)
                    self.assertIn("no menu of repository families", printed)
                    self.assertIn(named, printed)
                    self.assertIn("set GITHUB_TOKEN in the env of this step", printed)
                    variables["GITHUB_TOKEN"] = "fixture-workflow"
                    self.assertEqual(
                        self.token_of_build(mode, **variables), ("fixture-workflow", "")
                    )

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
                "/tools/grapharch", "build", "my docs", "--target", "urn:example:site",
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

    def test_build_mode_takes_no_input_that_the_build_finds_itself(self):
        for name in ["DEFINITIONS", "PROJECT", "EDITION"]:
            with self.subTest(name=name), patch.dict(
                os.environ, self.build_environment(Path("/w"), **{name: "x"}), clear=True
            ), self.assertRaisesRegex(ValueError, name.lower()):
                build_action.configuration()

    def test_html_and_bookshelf_reports_do_not_require_a_single_pdf(self):
        for include_pdf_key in [True, False]:
            with self.subTest(include_pdf_key=include_pdf_key), tempfile.TemporaryDirectory() as temporary:
                root = Path(temporary)
                output = root / "build/my docs"
                publication = output / "specification"
                publication.mkdir(parents=True)
                (publication / "index.html").write_text("spec")
                (output / "documentation.nq").write_text("kg")
                report = {"schema_version": 1, "publication_path": str(publication), "kg_path": str(output / "documentation.nq")}
                if include_pdf_key:
                    report["pdf_path"] = None
                with patch.dict(os.environ, self.environment(root)), patch.object(build_action.subprocess, "run", return_value=subprocess.CompletedProcess([], 0, json.dumps(report))):
                    if include_pdf_key:
                        self.assertEqual(build_action.main(), 0)
                        self.assertIn("pdf-path=\n", (root / "outputs").read_text())
                    else:
                        with self.assertRaisesRegex(ValueError, "pdf_path"):
                            build_action.main()

    def test_exact_failure_status_without_report_or_fallback(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            with (
                patch.dict(os.environ, self.environment(root)),
                patch.object(
                    build_action.subprocess,
                    "run",
                    return_value=subprocess.CompletedProcess([], 37, "not json"),
                ) as run,
            ):
                self.assertEqual(build_action.main(), 37)
            self.assertEqual(run.call_count, 1)
            self.assertFalse((root / "outputs").exists())

    def test_rejects_malformed_success_reports(self):
        for report in ["human output", "{}", '{"publication_path":"line\\nbreak"}']:
            with (
                self.subTest(report=report),
                tempfile.TemporaryDirectory() as temporary,
            ):
                root = Path(temporary)
                with (
                    patch.dict(os.environ, self.environment(root)),
                    patch.object(
                        build_action.subprocess,
                        "run",
                        return_value=subprocess.CompletedProcess([], 0, report),
                    ),
                    self.assertRaises(ValueError),
                ):
                    build_action.main()
                self.assertFalse((root / "outputs").exists())

    def test_edition_input_is_passed_to_the_build(self):
        with tempfile.TemporaryDirectory() as temporary:
            environment = self.environment(Path(temporary))
            environment["GRAPHARCH_EDITION"] = "pr-23"
            with patch.dict(os.environ, environment):
                arguments = build_action.configuration()
            self.assertEqual(arguments[-2:], ["--edition", "pr-23"])
            del environment["GRAPHARCH_EDITION"]
            with patch.dict(os.environ, environment, clear=True):
                self.assertNotIn("--edition", build_action.configuration())

    def test_install_mode_does_not_run_another_command(self):
        with (
            patch.dict(os.environ, {"GRAPHARCH_MODE": "install"}),
            patch.object(build_action.subprocess, "run") as run,
        ):
            self.assertEqual(build_action.main(), 0)
            run.assert_not_called()

    def test_missing_inputs_and_unknown_modes_fail_before_execution(self):
        for override in [
            {"GRAPHARCH_MODE": "shell"},
            {"GRAPHARCH_DEFINITIONS": ""},
            {"GRAPHARCH_SOURCE_KIND": "auto"},
        ]:
            with tempfile.TemporaryDirectory() as temporary:
                environment = self.environment(Path(temporary)) | override
                with (
                    patch.dict(os.environ, environment),
                    patch.object(build_action.subprocess, "run") as run,
                    self.assertRaises(ValueError),
                ):
                    build_action.main()
                run.assert_not_called()

    def test_report_paths_must_exist_under_requested_output(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            report = {
                "schema_version": 1,
                "publication_path": str(root),
                "pdf_path": str(root / "spec.pdf"),
                "kg_path": str(root / "documentation.nq"),
            }
            with (
                patch.dict(os.environ, self.environment(root)),
                patch.object(
                    build_action.subprocess,
                    "run",
                    return_value=subprocess.CompletedProcess([], 0, json.dumps(report)),
                ),
                self.assertRaisesRegex(ValueError, "output root"),
            ):
                build_action.main()
            self.assertFalse((root / "outputs").exists())

    def test_checkout_mode_is_explicit(self):
        with tempfile.TemporaryDirectory() as temporary:
            environment = self.environment(Path(temporary)) | {
                "GRAPHARCH_SOURCE_KIND": "checkout"
            }
            with (
                patch.dict(os.environ, environment),
                patch.object(
                    build_action.subprocess,
                    "run",
                    return_value=subprocess.CompletedProcess([], 37, ""),
                ) as run,
            ):
                self.assertEqual(build_action.main(), 37)
            command = run.call_args.args[0]
            self.assertIn("--local-repository", command)
            self.assertNotIn("--source", command)

    def test_embedded_hints_need_no_external_definitions_or_identifiers(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            environment = self.environment(root) | {
                "GRAPHARCH_DEFINITIONS": "",
                "GRAPHARCH_PROJECT": "",
                "GRAPHARCH_TARGET": "",
            }
            with patch.dict(os.environ, environment):
                self.assertEqual(
                    build_action.configuration(),
                    [
                        "publication", "build-family", "--source",
                        "sources with spaces", "--output-root",
                        str(root / "build/my docs"),
                    ],
                )
