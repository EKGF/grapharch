"""Windows and macOS run the unit tests and the platform-sensitive suites."""
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).parents[1]))
import ci_platform_tests as platform

ROOT = Path(__file__).resolve().parents[2]


class PlatformTests(unittest.TestCase):
    def test_every_platform_suite_is_an_integration_test(self):
        self.assertTrue(platform.PLATFORM_TESTS)
        self.assertEqual(len(set(platform.PLATFORM_TESTS)), len(platform.PLATFORM_TESTS))
        for name in platform.PLATFORM_TESTS:
            self.assertTrue((ROOT / 'tests' / f'{name}.rs').is_file(), name)

    def test_command_runs_unit_tests_and_only_the_platform_suites(self):
        command = platform.command()
        self.assertEqual(command[:4], ['cargo', 'nextest', 'run', '--locked'])
        self.assertIn('--all-features', command)
        self.assertIn('--lib', command)
        self.assertIn('--no-fail-fast', command)
        # A slow runner's timeout is retried, and reported as flaky.
        self.assertEqual(command[command.index('--retries') + 1], '2')
        suites = [command[i + 1] for i, part in enumerate(command) if part == '--test']
        self.assertEqual(suites, list(platform.PLATFORM_TESTS))


if __name__ == '__main__':
    unittest.main()
