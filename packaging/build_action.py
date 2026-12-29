"""Run `grapharch build` with explicit arguments and say what it published."""

import os
import re
import signal
import subprocess
import sys
from pathlib import Path


def required(name):
    value = os.environ.get(name, "")
    if not value or "\n" in value or "\r" in value or "\x00" in value:
        raise ValueError(
            f"{name.removeprefix('GRAPHARCH_').lower()} must be a nonempty single-line value"
        )
    return value


def configuration():
    """The arguments of `grapharch build`, or None to only install it."""
    mode = required("GRAPHARCH_MODE")
    if mode == "install":
        return None
    if mode != "build":
        raise ValueError("mode must be build or install")
    arguments = ["build", required("GRAPHARCH_SOURCE")]
    if os.environ.get("GRAPHARCH_TARGET", ""):
        arguments.extend(["--target", required("GRAPHARCH_TARGET")])
    arguments.extend(["--output", required("GRAPHARCH_OUTPUT")])
    return arguments


# One statement about an output that a build planned. GraphArch writes these
# IRIs in full, and no path of an output holds a quotation mark.
OUTPUT = re.compile(
    r"<(urn:grapharch:output:[^>]*)> "
    r"<https://ekgf\.org/ontology/grapharch#(outputKind|outputPath)> "
    r'(?:<https://ekgf\.org/ontology/grapharch#([A-Za-z]+)>|"([^"]*)") '
)


def planned_outputs(graph):
    """The path of each output that `graph` plans, by kind."""
    kinds, paths = {}, {}  # bounded: the outputs of one build.
    with graph.open(encoding="utf-8") as lines:
        for line in lines:
            if match := OUTPUT.match(line):
                output, _, kind, path = match.groups()
                if kind is None:
                    paths[output] = path
                else:
                    kinds.setdefault(kind, []).append(output)
    return {
        kind: [paths[output] for output in outputs if output in paths]
        for kind, outputs in kinds.items()
    }


def build_report(output_root):
    """What `grapharch build` published: its website, the PDF of the website
    and the documentation graph. Without a website, its only specification."""
    found = {"WebsiteOutput": [], "SpecificationOutput": [], "FamilyOutput": []}
    for graph in sorted(output_root.glob("documentation*.nq")):
        outputs = planned_outputs(graph)
        for kind in found:
            found[kind].extend(
                (path, graph, outputs) for path in outputs.get(kind, [])
            )
    pages = found["WebsiteOutput"] or [
        *found["SpecificationOutput"],
        *found["FamilyOutput"],
    ]
    # A version of a specification can have a website of its own, which is
    # part of the website around it.
    pages = [
        page
        for page in pages
        if not any(
            page[0] != around and page[0].startswith(around)
            for around, _, _ in pages
        )
    ]
    if len(pages) != 1:
        raise ValueError(
            f"the build published {len(pages)} websites or specifications; "
            "select one with target"
        )
    path, graph, outputs = pages[0]
    pdfs = [
        pdf
        for pdf in outputs.get("PdfOutput", [])
        if pdf.startswith(path) and "/" not in pdf[len(path):]
    ]
    return {
        "publication-path": output_root / path,
        "pdf-path": output_root / pdfs[0] if len(pdfs) == 1 else None,
        "kg-path": graph,
    }


def build_variables():
    """The environment of the build.

    A GITHUB_TOKEN of the workflow, also an empty one, is left as it is.
    Otherwise the build of a public repository gets the token of the action.
    That of any other does not: its website can be public, and with the token
    it would show what GitHub tells about the repository."""
    variables = dict(os.environ)
    token = variables.pop("GRAPHARCH_GITHUB_TOKEN", "")
    visibility = variables.pop("GRAPHARCH_REPOSITORY_VISIBILITY", "")
    if "GITHUB_TOKEN" in variables or not token:
        return variables
    if visibility == "public":
        variables["GITHUB_TOKEN"] = token
        return variables
    repository = (
        f"this {visibility} repository"
        if visibility in {"private", "internal"}
        else "this repository, whose visibility is not known"
    )
    print(
        "The website gets no menu of repository families: the action does not give "
        f"its token to the build of {repository}. For the menu, set GITHUB_TOKEN in "
        "the env of this step.",
        flush=True,
    )
    return variables


def main():
    arguments = configuration()
    if arguments is None or sys.argv[1:] == ["validate"]:
        return 0
    command = [required("GRAPHARCH_BINARY"), *arguments]
    result = subprocess.run(command, env=build_variables(), check=False)
    if result.returncode != 0:
        return result.returncode
    output_root = Path(required("GRAPHARCH_OUTPUT")).resolve()
    outputs = {}
    for key, value in build_report(output_root).items():
        if value is None:
            outputs[key] = ""
            continue
        path = value.resolve()
        if any(character in str(path) for character in "\n\r\x00"):
            raise ValueError(f"Invalid path of the build: {key}")
        if not path.is_relative_to(output_root) or path == output_root:
            raise ValueError(f"The build must publish under the output root: {key}")
        if key == "publication-path":
            index = (path / "index.html").resolve()
            if not index.is_file() or not index.is_relative_to(path):
                raise ValueError("Publication directory must contain index.html")
        elif not path.is_file():
            raise ValueError(f"The build published no such file: {key}")
        outputs[key] = str(path)
    with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf-8") as output:
        for key, value in outputs.items():
            output.write(f"{key}={value}\n")
    print(f"GraphArch publication: {outputs['publication-path']}")
    return 0


if __name__ == "__main__":
    try:
        status = main()
    except (OSError, ValueError) as error:
        print(f"GraphArch action: {error}", file=sys.stderr)
        sys.exit(1)
    if status < 0:
        # Preserve signal termination instead of converting it into success or a generic error.
        signal.signal(-status, signal.SIG_DFL)
        os.kill(os.getpid(), -status)
    sys.exit(status)
