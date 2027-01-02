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
REVISION = 'b' * 40
WORKFLOW = (ROOT / '.github/workflows/automatic-release.yml').read_text(encoding='utf-8')


def job(name):
    return re.split(r'\n  (?=[a-z-]+:\n)', WORKFLOW.split(f'\n  {name}:\n', 1)[1], maxsplit=1)[0]


class DailyRegistries(unittest.TestCase):
    def missing(self, wheels, crate):
        pypi = None if wheels is None else {'urls': [{}] * wheels}
        answers = {'https://pypi.org/pypi/grapharch/0.3.86/json': pypi,
                   'https://crates.io/api/v1/crates/grapharch/0.3.86': crate}
        with patch('daily_registries.read_json', side_effect=answers.__getitem__):
            return daily_registries.missing('0.3.86')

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
        def validate(run, jobs, repository, source, revision):
            if run['id'] == 3:
                raise ValueError('it only published')
        with (patch('daily_registries.api', return_value={'workflow_runs': [{'id': 1}, {'id': 3}, {'id': 2}]}),
              patch('daily_registries.jobs_for_run', return_value=[]),
              patch('daily_registries.validate_run', side_effect=validate)):
            self.assertEqual(daily_registries.producer('EKGF/grapharch', SOURCE, REVISION), 2)
        with (patch('daily_registries.api', return_value={'workflow_runs': []}),
              self.assertRaises(ValueError)):
            daily_registries.producer('EKGF/grapharch', SOURCE, REVISION)

    def test_a_run_that_finished_an_earlier_reservation_is_a_producer(self):
        asked = []

        def api(path):
            asked.append(path)
            return {'workflow_runs': [{'id': 5}] if REVISION in path else []}
        with (patch('daily_registries.api', side_effect=api),
              patch('daily_registries.jobs_for_run', return_value=[]),
              patch('daily_registries.validate_run') as validate):
            self.assertEqual(daily_registries.producer('EKGF/grapharch', SOURCE, REVISION), 5)
        self.assertEqual(len(asked), 2)
        self.assertEqual(validate.call_args.args[3:], (SOURCE, REVISION))

    def test_a_release_run_or_a_person_starts_the_registries(self):
        self.assertIn('schedule:', WORKFLOW)
        daily = job('start-daily-release')
        self.assertIn("if: github.event_name == 'schedule'", daily)
        # The whole release, not the registries alone.
        self.assertRegex(daily, r'gh workflow run automatic-release\.yml --repo "\$GITHUB_REPOSITORY" --ref main$')
        started = job('start-registries')
        self.assertIn('-f registries=true', started)
        self.assertIn('needs: [reserve, distribute]\n', started)
        # Also when there was nothing new to release; never after a release that failed.
        self.assertIn("needs.reserve.result == 'success' && (needs.reserve.outputs.ready != 'true' || "
                      "needs.distribute.result == 'success' || needs.distribute.outputs.released == 'true')", started)
        self.assertIn("if: github.event_name == 'workflow_dispatch' && inputs.registries", job('choose-registries'))
        for name, output in (('publish-pypi', 'pypi'), ('publish-crate', 'crates')):
            self.assertIn(f"if: needs.choose-registries.outputs.{output} == 'true'", job(name))
            self.assertIn('needs: choose-registries\n', job(name))

    def test_a_release_does_not_wait_for_the_registries(self):
        self.assertIn('!inputs.registries', job('reserve'))
        self.assertIn("inputs.registries && 'registries'", WORKFLOW)
        for name in ('reserve', 'platform-tests', 'distribute', 'publish-npm'):
            self.assertNotIn('choose-registries', job(name))


if __name__ == '__main__':
    unittest.main()
