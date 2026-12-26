"""Release builds install their own archive with Homebrew before publishing."""

import json
import re
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / 'packaging'))

import distribute  # noqa: E402
import homebrew_smoke  # noqa: E402

UNIX = [item for item in distribute.PLATFORMS if item['os'] != 'win32']


def write_archive(output, item, digest):
    archive = f"grapharch-{item['target']}.zip"
    (output / archive).write_text(item['key'])
    (output / f"grapharch-{item['target']}.json").write_text(
        json.dumps({'archive': archive, 'archive_sha256': digest}))


class HomebrewSmokeTests(unittest.TestCase):
    def candidate(self, item, root):
        output = root / 'dist'
        output.mkdir()
        write_archive(output, item, 'a' * 64)
        with patch.object(homebrew_smoke, 'verify'):
            formula = homebrew_smoke.candidate_formula(output, item['target'], root)
        return formula, homebrew_smoke.local_repository(root)

    def test_the_formula_downloads_this_platforms_archive_from_the_local_copy(self):
        for item in UNIX:
            with self.subTest(item['key']), tempfile.TemporaryDirectory() as temporary:
                formula, repository = self.candidate(item, Path(temporary).resolve())
                url = (f"{repository.as_uri()}/releases/download/v{distribute.version()}"
                       f"/grapharch-{item['target']}.zip")
                self.assertIn(f'url "{url}"\n      sha256 "{"a" * 64}"', formula)
                copied = Path(url.removeprefix('file://'))
                self.assertEqual(copied.read_text(), item['key'])

    def test_the_formula_differs_from_the_released_one_only_in_location_and_checksums(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary).resolve()
            formula, repository = self.candidate(UNIX[0], root)
            release = root / 'release'
            release.mkdir()
            for item in UNIX:
                write_archive(release, item, 'b' * 64)
            with patch.object(distribute, 'verify'):
                distribute.homebrew(release, release / 'grapharch.rb')
            released = (release / 'grapharch.rb').read_text()
        self.assertNotEqual(formula, released)

        def without_checksums(text):
            return re.sub(r'sha256 "[0-9a-f]{64}"', 'sha256', text)

        self.assertEqual(without_checksums(formula).replace(repository.as_uri(), distribute.REPOSITORY),
                         without_checksums(released))

    def test_homebrew_reads_the_version_as_from_a_github_release(self):
        # Homebrew's own rule. Without it, x86_64-unknown-linux-gnu in the
        # archive name counts as version 64-unknown-linux-gnu.
        rule = r'github\.com/.+/releases/download/(?:[rvV]_?)?(\d+(?:\.\d+)+)/'
        for item in UNIX:
            with self.subTest(item['key']), tempfile.TemporaryDirectory() as temporary:
                formula, _ = self.candidate(item, Path(temporary).resolve())
                self.assertEqual(re.findall(rule, formula), [distribute.version()] * len(UNIX))

    def test_windows_is_refused(self):
        with tempfile.TemporaryDirectory() as temporary, self.assertRaisesRegex(ValueError, 'Windows'):
            homebrew_smoke.candidate_formula(
                Path(temporary), 'x86_64-pc-windows-msvc', Path(temporary))

    def test_every_unix_build_runs_it_before_its_archive_is_uploaded(self):
        workflow = (ROOT / '.github/workflows/distribute.yml').read_text()
        job = workflow.split('  binaries:\n', 1)[1].split('  verify-artifacts:\n', 1)[0]
        step = job.split('      - name: Verify the Homebrew install on the native runner\n', 1)
        self.assertEqual(len(step), 2)
        self.assertTrue(step[1].startswith("        if: matrix.os != 'win32'\n"))
        self.assertIn('packaging/homebrew_smoke.py --target ${{ matrix.target }} --output dist', step[1])
        self.assertIn('actions/upload-artifact', step[1])
        self.assertNotIn('actions/upload-artifact', step[0])


if __name__ == '__main__':
    unittest.main()
