"""How the workflows publish a release to each registry."""
import re
from pathlib import Path
import unittest


class Publication(unittest.TestCase):
    def test_intentionally_skipped_source_retest_does_not_skip_publication_descendants(self):
        root = Path(__file__).parents[2]
        workflow = (root / '.github/workflows/distribute.yml').read_text()
        for job, dependency in [('assemble', 'binaries'), ('github-release', 'assemble'),
                                ('publish-pypi', 'github-release'), ('publish-npm', 'github-release'),
                                ('publish-crate', 'github-release')]:
            section = re.split(r'\n  [a-z]', workflow.split('\n  ' + job + ':\n', 1)[1], maxsplit=1)[0]
            self.assertIn('!cancelled()', section)
            self.assertIn('needs.' + dependency + ".result == 'success'", section)

    def test_pypi_attestation_is_created_in_the_top_level_workflow(self):
        root = Path(__file__).parents[2]
        workflow = (root / '.github/workflows/automatic-release.yml').read_text()
        self.assertIn('  publish-pypi:\n', workflow)
        section = workflow.split('  publish-pypi:\n', 1)[1].split('  publish-crate:', 1)[0]
        self.assertIn('pypa/gh-action-pypi-publish@release/v1', section)
        self.assertIn('environment: pypi', section)
        self.assertIn('id-token: write', section)
        self.assertNotIn('attestations: false', section)

    def test_npm_provenance_is_created_in_the_top_level_workflow(self):
        root = Path(__file__).parents[2]
        workflow = (root / '.github/workflows/automatic-release.yml').read_text()
        section = re.split(r'\n  [a-z]', workflow.split('\n  publish-npm:\n', 1)[1], maxsplit=1)[0]
        self.assertIn('packaging/publish_npm.py', section)
        self.assertIn('environment: npm', section)
        self.assertIn('id-token: write', section)
        self.assertIn("needs.distribute.outputs.released == 'true'", section)

    def test_crates_are_published_with_a_token_that_can_create_crates(self):
        root = Path(__file__).parents[2]
        for name in ('distribute.yml', 'automatic-release.yml'):
            workflow = (root / '.github/workflows' / name).read_text()
            section = re.split(r'\n  [a-z]', workflow.split('\n  publish-crate:\n', 1)[1], maxsplit=1)[0]
            self.assertIn('environment: crates-io', section)
            self.assertIn('CARGO_REGISTRY_TOKEN: ${{ secrets.CRATES_IO_TOKEN }}', section)
            self.assertNotIn('crates-io-auth-action', section)
            self.assertNotIn('id-token: write', section)

    def test_registries_publish_independently(self):
        root = Path(__file__).parents[2]
        workflow = (root / '.github/workflows/automatic-release.yml').read_text()
        for job in ('publish-pypi', 'publish-crate', 'publish-npm'):
            section = re.split(r'\n  [a-z]', workflow.split('\n  ' + job + ':\n', 1)[1], maxsplit=1)[0]
            self.assertNotIn('needs.publish-', section)
