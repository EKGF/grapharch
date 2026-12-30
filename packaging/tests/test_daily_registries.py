"""PyPI and crates.io get the newest release once a day, whatever else is released."""
import re
from pathlib import Path
import sys
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / 'packaging'))
import daily_registries
from distribute import PLATFORMS

SOURCE = 'a' * 40
WORKFLOW = (ROOT / '.github/workflows/automatic-release.yml').read_text(encoding='utf-8')


def job(name):
    return re.split(r'\n  (?=[a-z-]+:\n)', WORKFLOW.split(f'\n  {name}:\n', 1)[1], maxsplit=1)[0]


class DailyRegistries(unittest.TestCase):
    def missing(self, wheels, crate):
        pypi = None if wheels is None else {'urls': [{}] * wheels}
        with patch('daily_registries.read_json',
                   side_effect=lambda url: pypi if 'pypi.org' in url else crate) as read:
            result = daily_registries.missing('0.3.86')
        for call in read.call_args_list:
            self.assertIn('0.3.86', call.args[0])
        return result

    def test_a_registry_with_the_whole_release_gets_nothing(self):
        self.assertEqual(self.missing(len(PLATFORMS), {}), {'pypi': False, 'crates': False})

    def test_a_registry_without_the_release_gets_it(self):
        self.assertEqual(self.missing(None, None), {'pypi': True, 'crates': True})
        self.assertEqual(self.missing(len(PLATFORMS), None), {'pypi': False, 'crates': True})

    def test_a_partial_upload_to_pypi_is_resumed(self):
        self.assertTrue(self.missing(len(PLATFORMS) - 1, {})['pypi'])

    def test_the_source_comes_from_the_release_commit(self):
        message = f'chore(release): publish 0.3.86\n\nGraphArch-Release-Source: {SOURCE}\nOther: x'
        self.assertEqual(daily_registries.release_source(message), SOURCE)
        with self.assertRaises(ValueError):
            daily_registries.release_source('chore: something else')

    def test_the_producer_is_the_newest_run_with_all_artifacts(self):
        def validate(run, jobs, repository, source):
            if run['id'] == 3:
                raise ValueError('it only published')
        with (patch('daily_registries.api', return_value={'workflow_runs': [{'id': 1}, {'id': 3}, {'id': 2}]}),
              patch('daily_registries.jobs_for_run', return_value=[]),
              patch('daily_registries.validate_run', side_effect=validate)):
            self.assertEqual(daily_registries.producer('EKGF/grapharch', SOURCE), 2)
        with (patch('daily_registries.api', return_value={'workflow_runs': []}),
              self.assertRaises(ValueError)):
            daily_registries.producer('EKGF/grapharch', SOURCE)

    def test_only_the_daily_run_or_a_person_starts_the_publication(self):
        self.assertIn('schedule:', WORKFLOW)
        self.assertIn("if: github.event_name == 'schedule'", job('start-daily-registries'))
        self.assertIn('-f registries=true', job('start-daily-registries'))
        self.assertIn("if: github.event_name == 'workflow_dispatch' && inputs.registries", job('choose-registries'))
        for name, output in (('publish-pypi', 'pypi'), ('publish-crate', 'crates')):
            self.assertIn(f"if: needs.choose-registries.outputs.{output} == 'true'", job(name))
            self.assertIn('needs: choose-registries\n', job(name))

    def test_a_release_does_not_wait_for_the_registries(self):
        self.assertIn('!inputs.registries', job('reserve'))
        self.assertIn("inputs.registries) && 'registries'", WORKFLOW)
        for name in ('reserve', 'distribute', 'dispatch-publication', 'publish-npm', 'action-refs'):
            self.assertNotIn('choose-registries', job(name))


if __name__ == '__main__':
    unittest.main()
