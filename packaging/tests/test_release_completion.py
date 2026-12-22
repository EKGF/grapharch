"""A successful outer workflow is insufficient when publication jobs were skipped."""
import sys
import re
from pathlib import Path
import unittest
sys.path.insert(0, str(Path(__file__).parents[1]))
from action_refs import require_complete_publication


class Completion(unittest.TestCase):
    def records(self):
        names = ['assemble', 'github-release', 'publish-pypi', 'publish-npm', 'publish-crate']
        return [{'id': index, 'name': 'distribute / ' + name, 'conclusion': 'success'}
                for index, name in enumerate(names)] + [
                    {'id': 10 + index, 'name': f'distribute / binaries (target{index})', 'conclusion': 'success'}
                    for index in range(5)]

    def test_every_real_publication_stage_must_succeed_before_action_upgrade(self):
        require_complete_publication(self.records())
        for state in ['skipped', 'failure', None]:
            records = self.records()
            records[0]['conclusion'] = state
            with self.assertRaises(ValueError):
                require_complete_publication(records)
        with self.assertRaises(ValueError):
            require_complete_publication(self.records()[:-1])

    def test_retry_uses_latest_result_for_each_stage(self):
        records = self.records()
        records.append({'id': 100, 'name': 'distribute / publish-npm', 'conclusion': 'failure'})
        with self.assertRaises(ValueError):
            require_complete_publication(records)
        records.append({'id': 101, 'name': 'distribute / publish-npm', 'conclusion': 'success'})
        require_complete_publication(records)

    def test_intentionally_skipped_source_retest_does_not_skip_publication_descendants(self):
        root = Path(__file__).parents[2]
        workflow = (root / '.github/workflows/distribute.yml').read_text()
        for job, dependency in [('assemble', 'binaries'), ('github-release', 'assemble'),
                                ('publish-pypi', 'github-release'), ('publish-npm', 'github-release'),
                                ('publish-crate', 'github-release')]:
            section = re.split(r'\n  [a-z]', workflow.split('\n  ' + job + ':\n', 1)[1], maxsplit=1)[0]
            self.assertIn('!cancelled()', section)
            self.assertIn('needs.' + dependency + ".result == 'success'", section)
        refs = (root / '.github/workflows/automatic-release.yml').read_text().split('  action-refs:', 1)[1]
        self.assertIn('actions: read', refs)
        self.assertIn('GH_TOKEN:', refs)

    def test_verified_artifact_reuse_requires_all_real_publication_stages(self):
        records = [job for job in self.records() if not job['name'].startswith('distribute / binaries (')]
        with self.assertRaises(ValueError):
            require_complete_publication(records)
        records.append({'id': 100, 'name': 'distribute / verify-artifacts', 'conclusion': 'success'})
        require_complete_publication(records)
        records[0]['conclusion'] = 'skipped'
        with self.assertRaises(ValueError):
            require_complete_publication(records)

    def test_pypi_attestation_is_created_in_the_top_level_workflow(self):
        root = Path(__file__).parents[2]
        workflow = (root / '.github/workflows/automatic-release.yml').read_text()
        self.assertIn('  publish-pypi:\n', workflow)
        section = workflow.split('  publish-pypi:\n', 1)[1].split('  action-refs:', 1)[0]
        self.assertIn('pypa/gh-action-pypi-publish@release/v1', section)
        self.assertIn('environment: pypi', section)
        self.assertIn('id-token: write', section)
        self.assertNotIn('attestations: false', section)
        self.assertIn('registries-in-caller: true', workflow)
        self.assertIn('needs.publish-pypi.result == \'success\'', workflow)

    def test_top_level_pypi_failure_blocks_completion(self):
        records = self.records()
        records = [job for job in records if job['name'] != 'distribute / publish-pypi']
        records.append({'id': 99, 'name': 'publish-pypi', 'conclusion': 'success'})
        require_complete_publication(records)
        records[-1]['conclusion'] = 'failure'
        with self.assertRaises(ValueError):
            require_complete_publication(records)

    def test_npm_provenance_is_created_in_the_top_level_workflow(self):
        root = Path(__file__).parents[2]
        workflow = (root / '.github/workflows/automatic-release.yml').read_text()
        section = workflow.split('\n  publish-npm:\n', 1)[1].split('\n  action-refs:', 1)[0]
        self.assertIn('packaging/publish_npm.py', section)
        self.assertIn('environment: npm', section)
        self.assertIn('id-token: write', section)
        self.assertIn("needs.distribute.outputs.released == 'true'", section)
        self.assertIn("needs.publish-npm.result == 'success'", workflow.split('  action-refs:', 1)[1])

    def test_crates_are_published_with_a_token_that_can_create_crates(self):
        root = Path(__file__).parents[2]
        workflow = (root / '.github/workflows/distribute.yml').read_text()
        section = re.split(r'\n  [a-z]', workflow.split('\n  publish-crate:\n', 1)[1], maxsplit=1)[0]
        self.assertIn('environment: crates-io', section)
        self.assertIn('CARGO_REGISTRY_TOKEN: ${{ secrets.CRATES_IO_TOKEN }}', section)
        self.assertNotIn('crates-io-auth-action', section)
        self.assertNotIn('id-token: write', section)

    def test_registries_publish_independently_but_action_refs_need_all(self):
        root = Path(__file__).parents[2]
        workflow = (root / '.github/workflows/automatic-release.yml').read_text()
        for job in ('publish-pypi', 'publish-npm'):
            section = workflow.split('\n  ' + job + ':\n', 1)[1].split('\n  ', 1)[0]
            self.assertNotIn('needs.publish-', section)
        self.assertIn('needs: [reserve, distribute, publish-pypi, publish-npm]', workflow)

    def test_top_level_npm_failure_blocks_completion(self):
        records = [job for job in self.records() if job['name'] != 'distribute / publish-npm']
        records.append({'id': 98, 'name': 'publish-npm', 'conclusion': 'success'})
        require_complete_publication(records)
        records[-1]['conclusion'] = 'failure'
        with self.assertRaises(ValueError):
            require_complete_publication(records)
