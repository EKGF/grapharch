"""An older release stops before it publishes behind a newer one."""
import re
from pathlib import Path
import sys
import unittest

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / 'packaging'))
from superseded import newest, refusal

GUARD = 'packaging/superseded.py --version "$RELEASE_VERSION" --by '


def job(workflow, name):
    text = (ROOT / '.github/workflows' / workflow).read_text(encoding='utf-8')
    return re.split(r'\n  (?=[a-z-]+:\n)', text.split(f'\n  {name}:\n', 1)[1], maxsplit=1)[0]


class Superseded(unittest.TestCase):
    def test_a_newer_version_stops_an_older_one(self):
        reason = refusal('0.3.30', ['v0.3.29', 'v0.3.30', 'v0.3.31'], 'released')
        self.assertIn('0.3.30 is superseded: 0.3.31 is already released', reason)

    def test_the_newest_version_continues(self):
        self.assertIsNone(refusal('0.3.31', ['v0.3.29', 'v0.3.30', 'v0.3.31'], 'released'))
        self.assertIsNone(refusal('0.3.31', ['v0.3.29'], 'released'))
        self.assertIsNone(refusal('0.3.31', [], 'released'))

    def test_versions_are_compared_as_numbers(self):
        self.assertIsNotNone(refusal('0.3.9', ['v0.3.10'], 'reserved'))
        self.assertIsNone(refusal('0.3.10', ['v0.3.9'], 'reserved'))

    def test_other_tags_are_no_versions(self):
        self.assertEqual(str(newest(['v1', 'latest', 'v0.3.2', 'v0.4.0-rc.1'])), '0.3.2')

    def test_an_invalid_version_is_refused(self):
        with self.assertRaises(ValueError):
            refusal('next', ['v0.3.2'], 'released')

    def test_every_publishing_job_checks_first(self):
        jobs = [('distribute.yml', 'github-release',
                 "${{ inputs.artifact-run == '' && 'reservation' || 'release' }}", 'softprops/action-gh-release'),
                ('distribute.yml', 'publish-pypi', 'release', 'pypa/gh-action-pypi-publish'),
                ('distribute.yml', 'publish-npm', 'release', 'packaging/publish_npm.py'),
                ('distribute.yml', 'publish-crate', 'release', 'packaging/publish_crate.py'),
                ('automatic-release.yml', 'publish-pypi', 'release', 'pypa/gh-action-pypi-publish'),
                ('automatic-release.yml', 'publish-crate', 'release', 'packaging/publish_crate.py'),
                ('automatic-release.yml', 'publish-npm', 'release', 'packaging/publish_npm.py')]
        for workflow, name, by, publication in jobs:
            with self.subTest(workflow=workflow, job=name):
                text = job(workflow, name)
                self.assertIn(GUARD + by, text)
                self.assertLess(text.index(GUARD), text.index(publication))


if __name__ == '__main__':
    unittest.main()
