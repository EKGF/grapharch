"""Keep the EKGF installation guidance ordered around native uv tools."""
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
PAGE = ROOT / 'docs/usage/getting-started.md'
TOOL = 'grapharch'


class InstallDocsTests(unittest.TestCase):
    def test_readme_links_install_and_action_topics(self):
        text = (ROOT / 'README.md').read_text()
        self.assertIn(f"https://ekgf.github.io/{TOOL}/usage/getting-started/", text)
        self.assertIn(f"https://ekgf.github.io/{TOOL}/usage/github-actions/", text)
        self.assertNotIn(f"pip install {TOOL}", text)

    def test_installation_channels_are_complete_and_uv_first(self):
        text = PAGE.read_text()
        headings = ["## Install with uv", "## Install with pip", "## Install with pipx",
                    "## Install with Homebrew", "## Download a standalone executable",
                    "## Install with Cargo", "## Install with npm", "## Supported platforms", "## Check the installation"]
        positions = [text.index(heading) for heading in headings]
        self.assertEqual(positions, sorted(positions))
        for command in (f"uv tool install {TOOL}", f"uvx {TOOL} --help",
                        f"uv tool upgrade {TOOL}", f"uv add --dev {TOOL}", f"uv run {TOOL} --help", f"python -m pip install {TOOL}",
                        f"pipx install {TOOL}", f"brew install ekgf/tap/{TOOL}",
                        f"cargo binstall {TOOL}", f"cargo install {TOOL} --locked"):
            self.assertIn(command, text)
        self.assertIn(f"https://github.com/EKGF/{TOOL}/releases", text)
        self.assertIn("SHA-256", text)
        self.assertIn(f"npm install --save-dev @ekgf/{TOOL}", text)
        self.assertNotIn("cargo build --release", text)
        self.assertNotIn("## Build from source", text)


if __name__ == "__main__":
    unittest.main()
