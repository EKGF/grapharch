"""The Action passes the address of the published website to later steps."""
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]
SCRIPT = ROOT / 'packaging/site_address.py'


@unittest.skipIf(os.name == 'nt', 'the stand-in for the binary is a shell script')
class SiteAddress(unittest.TestCase):
    def run_step(self, program, **variables):
        with tempfile.TemporaryDirectory() as directory:
            binary = Path(directory, 'grapharch')
            binary.write_text('#!/bin/sh\n' + program)
            binary.chmod(0o755)
            environment = Path(directory, 'environment')
            environment.touch()
            result = subprocess.run(
                [sys.executable, '-B', str(SCRIPT)], text=True, capture_output=True,
                env={'PATH': os.environ['PATH'], 'GRAPHARCH_BINARY': str(binary),
                     'GITHUB_SERVER_URL': 'https://github.com',
                     'GITHUB_REPOSITORY': 'o/r',
                     'GITHUB_ENV': str(environment), **variables})
            return result, environment.read_text()

    def test_the_address_of_the_repository_is_passed_on(self):
        result, environment = self.run_step(
            '[ "$*" = "site-url --repository https://github.com/o/r" ] || exit 9\n'
            'echo https://o.github.io/r/\n')
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(environment, 'GRAPHARCH_SITE_URL=https://o.github.io/r/\n')

    def test_an_unknown_address_does_not_fail_the_job(self):
        result, environment = self.run_step(
            'echo "error: o/r has no GitHub Pages site" >&2\nexit 1\n')
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn('o/r has no GitHub Pages site', result.stdout)
        self.assertEqual(environment, '')

    def test_an_address_that_the_workflow_states_is_kept(self):
        result, environment = self.run_step(
            'exit 9\n', GRAPHARCH_SITE_URL='https://docs.example.org/')
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(environment, '')

    def test_other_output_is_never_written_to_the_environment(self):
        result, environment = self.run_step('printf "https://a/\\nPATH=/x\\n"\n')
        self.assertNotEqual(result.returncode, 0)
        self.assertEqual(environment, '')

    def test_the_action_runs_it_before_grapharch_build(self):
        action = (ROOT / '.github/actions/grapharch/action.yml').read_text()
        before, found = action.split('- name: Find the public address', 1)
        step, after = found.split('\n    - ', 1)
        # It needs the installed program, and the build needs its result.
        self.assertIn('- id: source-install', before)
        self.assertIn('packaging/build_action.py"', after)
        self.assertIn("if: inputs.mode == 'install' || inputs.mode == 'build'\n", step)
        self.assertIn('GITHUB_TOKEN: ${{ github.token }}', step)
        self.assertIn('packaging/site_address.py', step)


if __name__ == '__main__':
    unittest.main()
