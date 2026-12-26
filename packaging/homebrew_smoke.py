"""Install the built archive with Homebrew, from a formula like the one of the release.

The formula comes from the generator that writes the released one. It differs
only in where it downloads from, a local copy of the release, and in the
checksums of the archives that other machines build.
"""

import argparse
import json
import os
import shutil
import subprocess
import tempfile
from pathlib import Path

from distribute import (
    PLATFORMS,
    REPOSITORY,
    homebrew_formula,
    verify,
    version,
)
from distribute import (
    platform as release_platform,
)

TAP = "grapharch/release-candidate"
FORMULA = f"{TAP}/grapharch"
ENVIRONMENT = {
    "HOMEBREW_NO_AUTO_UPDATE": "1",
    "HOMEBREW_NO_INSTALL_CLEANUP": "1",
    "HOMEBREW_NO_ANALYTICS": "1",
    "HOMEBREW_NO_ENV_HINTS": "1",
}


def brew(*arguments: str) -> None:
    subprocess.run(["brew", *arguments], env=os.environ | ENVIRONMENT, check=True)


def local_repository(root: Path) -> Path:
    """Where `root` holds the repository. Homebrew reads the version from the
    address, by a rule for GitHub releases, so the path includes the host."""
    return root / REPOSITORY.removeprefix("https://")


def candidate_formula(output: Path, target: str, root: Path) -> str:
    """Copy this platform's archive to a local release below `root`, and
    return the formula that downloads it from there."""
    item = release_platform(target)
    if item["os"] == "win32":
        raise ValueError("Homebrew does not support Windows")
    verify(output, target)
    manifest = json.loads((output / f"grapharch-{target}.json").read_text(encoding="utf-8"))
    repository = local_repository(root)
    release = repository / "releases/download" / f"v{version()}"
    release.mkdir(parents=True)
    shutil.copy2(output / manifest["archive"], release)
    archives = {
        other["key"]: (f"grapharch-{other['target']}.zip", "0" * 64)
        for other in PLATFORMS
        if other["os"] != "win32"
    }
    archives[item["key"]] = (manifest["archive"], manifest["archive_sha256"])
    return homebrew_formula(archives, repository.as_uri())


def smoke(output: Path, target: str) -> None:
    with tempfile.TemporaryDirectory(prefix="grapharch-homebrew-smoke-") as temporary:
        formula = candidate_formula(output.resolve(), target, Path(temporary).resolve())
        repository = subprocess.check_output(["brew", "--repository"], text=True).strip()
        user, name = TAP.split("/")
        tap = Path(repository) / "Library/Taps" / user / f"homebrew-{name}"
        # Fails when the tap exists: this must never replace somebody's tap.
        (tap / "Formula").mkdir(parents=True)
        try:
            (tap / "Formula/grapharch.rb").write_text(formula, encoding="utf-8")
            brew("trust", TAP)
            brew("style", FORMULA)
            brew("install", FORMULA)
            try:
                brew("test", FORMULA)
            finally:
                brew("uninstall", FORMULA)
        finally:
            shutil.rmtree(tap)
    print(f"Homebrew install test passed: {target}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--target", required=True)
    args = parser.parse_args()
    smoke(args.output, args.target)
