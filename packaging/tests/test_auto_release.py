"""Release eligibility must not mistake docs-only validation for a candidate."""
import sys
from pathlib import Path
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).parents[1]))
import auto_release
from auto_release import MainChecks, api, git, eligible, next_version, REQUIRED_JOBS, verify_proof, reject_bump_signal


class AutomaticRelease(unittest.TestCase):
    def test_breaking_changes_release_as_patches_and_bump_trailers_fail(self):
        reject_bump_signal('feat(api)!: change behavior\n\nBREAKING CHANGE: removed')
        for value in ('minor', 'major', 'patch'):
            with self.subTest(value=value), self.assertRaises(ValueError):
                reject_bump_signal(f'feat(api): change\n\nGraphArch-Release-Bump: {value}')

    def run_record(self):
        return dict(event='push', head_branch='main', head_sha='a' * 40,
                    conclusion='success', path='.github/workflows/rust-ci.yml',
                    head_repository=dict(full_name='EKGF/grapharch'))

    def test_only_full_successful_main_push_is_eligible(self):
        record = self.run_record()
        jobs = [dict(name=name, conclusion='success') for name in REQUIRED_JOBS]
        self.assertTrue(eligible(record, jobs, 'EKGF/grapharch'))
        # A release starts the checks of a commit that never got them; a pull request proves nothing.
        self.assertTrue(eligible(dict(record, event='workflow_dispatch'), jobs, 'EKGF/grapharch'))
        for key, value in [('event', 'pull_request'), ('event', 'schedule'), ('conclusion', 'failure'),
                           ('head_branch', 'feature/test')]:
            altered = dict(record, **{key: value})
            self.assertFalse(eligible(altered, jobs, 'EKGF/grapharch'))
        self.assertFalse(eligible(record, jobs[:-1], 'EKGF/grapharch'))
        self.assertFalse(eligible(record, jobs, 'attacker/grapharch'))

    def test_every_release_is_the_next_patch(self):
        self.assertEqual(next_version('0.2.2', ['v0.2.2', 'v0.5.7']), '0.5.8')
        self.assertEqual(next_version('1.9.3', ['v1.10.0']), '1.10.1')
        with self.assertRaises(TypeError):
            next_version('0.2.2', [], 'minor')
        with self.assertRaises(ValueError):
            next_version('0.2.2', ['v1.0.0'])
        with self.assertRaises(ValueError):
            next_version('1.0.0', ['v0.2.2'])

    def test_coordinator_is_serial_and_publisher_is_reused(self):
        root = Path(__file__).parents[2]
        workflow = (root / '.github/workflows/automatic-release.yml').read_text()
        self.assertNotIn('workflow_run', workflow)
        self.assertRegex(workflow, r"(?m)^on:\n  schedule:\n    - cron: '[^']+'\n  workflow_dispatch:\n")
        self.assertIn('cancel-in-progress: false', workflow)
        self.assertIn('uses: ./.github/workflows/distribute.yml', workflow)
        self.assertNotIn('publish-packages', workflow)
        self.assertNotIn('cargo build', workflow)

    RELEASE = ('chore(release): publish 0.3.101 [skip ci]\n\nGraphArch-Release-Source: ' + 'b' * 40
               + '\nGraphArch-Release-Run: 42')

    def candidate(self, message, listings=(), released=(), heads=('a' * 40,)):
        """`listings`: what each look at the runs of a commit finds, per workflow
        file; the last one stays. A list is for the first head, a dict per head.
        `heads`: the newest commit of main at each fetch; the last one stays."""
        if not isinstance(listings, dict):
            listings = {heads[0]: listings}
        fetched, looks, asked, slept = [], {}, [], []

        def git(*arguments):
            if arguments == ('rev-parse', 'origin/main'):
                fetched.append(heads[min(len(fetched), len(heads) - 1)])
                return fetched[-1]
            if arguments[:3] == ('show', '-s', '--format=%B'):
                return message
            return {('show', fetched[-1] + ':Cargo.toml'): '[workspace.package]\nversion = "0.3.101"\n'}[arguments]

        def api(path):
            asked.append(path)
            workflow = path.split('/workflows/', 1)[1].split('/', 1)[0]
            head = path.split('head_sha=', 1)[1].split('&', 1)[0]
            seen = looks.get((head, workflow), 0)
            looks[head, workflow] = seen + 1
            return {'workflow_runs': list(listings[head][min(seen, len(listings[head]) - 1)].get(workflow, ()))}
        with (patch('auto_release.subprocess.run') as ran, patch('auto_release.git', side_effect=git),
              patch('auto_release.api', side_effect=api), patch('builtins.print'),
              patch('auto_release.released_tags', return_value=list(released))):
            try:
                result = auto_release.newest_candidate('EKGF/grapharch', slept.append)
            except ValueError as error:
                result = error
        started = [call.args[0][3] for call in ran.call_args_list if call.args[0][:3] == ['gh', 'workflow', 'run']]
        return result, asked, started, slept

    @staticmethod
    def listing(run=9, **states):
        """Runs per workflow from a short state: passed, failed, cancelled, running or none."""
        record = {'passed': dict(status='completed', conclusion='success'),
                  'failed': dict(status='completed', conclusion='failure'),
                  'cancelled': dict(status='completed', conclusion='cancelled'),
                  'running': dict(status='in_progress', conclusion=None)}
        files = {'rust': 'rust-ci.yml', 'commits': 'check-commits.yml', 'packages': 'package-checks.yml'}
        return {files[name]: [dict(record[state], id=run, event='push')] if state != 'none' else []
                for name, state in states.items()}

    def test_a_release_takes_the_verified_run_of_the_newest_commit(self):
        passed = self.listing(rust='passed', commits='passed', packages='passed')
        passed['rust-ci.yml'] = [dict(id=7, event='push', status='completed', conclusion='failure'),
                                 dict(id=9, event='push', status='completed', conclusion='success'),
                                 dict(id=8, event='workflow_dispatch', status='completed', conclusion='success'),
                                 dict(id=11, event='schedule', status='completed', conclusion='success')]
        result, asked, started, slept = self.candidate('feat(core): something', [passed])
        self.assertEqual(result, 9)
        self.assertIn('/workflows/rust-ci.yml/runs?head_sha=' + 'a' * 40 + '&branch=main', asked[0])
        self.assertEqual((started, slept), ([], []))

    def test_a_commit_that_never_got_its_checks_gets_them_and_the_release_waits(self):
        # A merge made with the token of a workflow, as for Dependabot, starts no
        # workflow: 7776b5af (#775) had no run at all.
        nothing = self.listing(rust='none', commits='none', packages='none')
        running = self.listing(rust='running', commits='passed', packages='running')
        passed = self.listing(rust='passed', commits='passed', packages='passed')
        # Started runs are not listed at once, and are not started twice.
        result, _, started, slept = self.candidate('build(deps): bump', [nothing, nothing, running, running, passed])
        self.assertEqual(result, 9)
        self.assertEqual(sorted(started), ['check-commits.yml', 'package-checks.yml', 'rust-ci.yml'])
        self.assertEqual(slept, [MainChecks.INTERVAL] * 4)
        # Only the missing check is started.
        partly = self.listing(rust='passed', commits='passed', packages='none')
        self.assertEqual(self.candidate('build(deps): bump', [partly, passed])[2], ['package-checks.yml'])

    def test_a_release_waits_for_checks_that_are_still_running_but_not_without_end(self):
        running = self.listing(rust='running', commits='passed', packages='passed')
        passed = self.listing(rust='passed', commits='passed', packages='passed')
        result, _, started, slept = self.candidate('feat(core): something', [running, running, passed])
        self.assertEqual((result, started, len(slept)), (9, [], 2))
        result, _, started, slept = self.candidate('feat(core): something', [running])
        self.assertRegex(str(result), 'did not finish within 90 minutes: Rust CI; start this workflow again')
        self.assertEqual(sum(slept), MainChecks.LIMIT)

    def test_a_failed_check_stops_the_release_at_once(self):
        for states, name in ((dict(rust='failed', commits='passed', packages='passed'), 'Rust CI'),
                             (dict(rust='running', commits='failed', packages='passed'), 'Check Commits'),
                             (dict(rust='passed', commits='passed', packages='failed'), 'Package checks')):
            with self.subTest(name=name):
                result, _, started, slept = self.candidate('feat(core): something', [self.listing(**states)])
                self.assertIsInstance(result, ValueError)
                self.assertRegex(str(result), f'is not verified: {name} concluded failure')
                self.assertEqual((started, slept), ([], []))

    def test_a_release_goes_on_with_the_newest_commit_when_main_advances_while_it_waits(self):
        old, new = 'a' * 40, 'c' * 40
        running = self.listing(rust='running', commits='passed', packages='passed')
        nothing = self.listing(rust='none', commits='none', packages='none')
        passed = self.listing(run=12, rust='passed', commits='passed', packages='passed')
        # Checks that it starts are those of the newest commit, so it must not
        # go on waiting for the older one.
        result, asked, started, slept = self.candidate('build(deps): bump', {old: [running], new: [nothing, passed]},
                                                       heads=(old, old, new))
        self.assertEqual(result, 12)
        self.assertEqual(sorted(started), ['check-commits.yml', 'package-checks.yml', 'rust-ci.yml'])
        self.assertEqual(len(slept), 3)
        self.assertIn('head_sha=' + new, asked[-1])

    def test_a_check_that_a_newer_push_cancelled_is_no_failure(self):
        old, new = 'a' * 40, 'c' * 40
        cancelled = self.listing(rust='cancelled', commits='passed', packages='passed')
        passed = self.listing(run=12, rust='passed', commits='passed', packages='passed')
        # main is looked at again before a failure is judged.
        result, _, started, slept = self.candidate('feat(core): x', {old: [cancelled], new: [passed]}, heads=(old, new))
        self.assertEqual((result, started, slept), (12, [], []))
        # Cancelled while its commit is still the newest: that is a failure.
        result = self.candidate('feat(core): x', [cancelled])[0]
        self.assertRegex(str(result), 'is not verified: Rust CI concluded cancelled')

    def test_a_main_that_keeps_advancing_fails_visibly_within_the_same_limit(self):
        running = self.listing(rust='running', commits='passed', packages='passed')
        heads = tuple(letter * 40 for letter in 'abcdef')
        result, _, _, slept = self.candidate('feat(core): x', {head: [running] for head in heads}, heads=heads)
        self.assertRegex(str(result), r'did not finish within 90 minutes: Rust CI; main advanced meanwhile \(moves: 5\)')
        self.assertEqual(sum(slept), MainChecks.LIMIT)

    def test_a_release_starts_over_when_main_advances_just_before_the_reservation(self):
        output = Path('/nonexistent/output')
        with (patch('auto_release.newest_candidate', side_effect=[5, 6]) as found,
              patch('auto_release.reserve', side_effect=[False, True]) as reserve, patch('builtins.print')):
            auto_release.prepare('EKGF/grapharch', None, output)
        self.assertEqual([call.args[1] for call in reserve.call_args_list], [5, 6])
        self.assertEqual(found.call_count, 2)
        # It never ends green without a release while there is something to release.
        with (patch('auto_release.newest_candidate', return_value=5), patch('builtins.print'),
              patch('auto_release.reserve', return_value=False) as reserve):
            with self.assertRaisesRegex(ValueError, 'main advanced before each of 3 reservations'):
                auto_release.prepare('EKGF/grapharch', None, output)
        self.assertEqual(reserve.call_count, auto_release.ATTEMPTS)
        # A run that a person named is theirs to judge: it is reported, not replaced.
        with patch('auto_release.reserve', return_value=False), patch('builtins.print') as said:
            auto_release.prepare('EKGF/grapharch', 42, output)
        self.assertIn('Superseded candidate', said.call_args.args[0])

    def test_a_released_commit_is_not_released_again_and_a_reserved_one_is_finished(self):
        self.assertIsNone(self.candidate(self.RELEASE, released=['v0.3.100', 'v0.3.101'])[0])
        result, asked, started, _ = self.candidate(self.RELEASE, released=['v0.3.100'])
        self.assertEqual((result, asked, started), (42, [], []))

    def test_nothing_is_reserved_when_the_newest_commit_is_released(self):
        with (patch('auto_release.newest_candidate', return_value=None), patch('auto_release.api') as asked,
              patch('builtins.print') as said):
            auto_release.prepare('EKGF/grapharch', None, Path('/nonexistent/output'))
        asked.assert_not_called()
        self.assertIn('nothing to release', said.call_args.args[0])

    def test_source_checks_must_include_package_and_commit_validation(self):
        run = self.run_record()
        jobs = dict(jobs=[dict(name=name, conclusion='success', steps=[dict(name='Verify portable release dependency graphs', conclusion='success')]) for name in REQUIRED_JOBS])
        checks = dict(workflow_runs=[dict(name=name, conclusion='success', id=index, event='push')
                                    for index, name in enumerate(('Check Commits', 'Package checks'))])
        with patch('auto_release.api', side_effect=[run, jobs, checks]):
            verify_proof('EKGF/grapharch', 42, 'a' * 40)
        checks['workflow_runs'][1]['conclusion'] = 'failure'
        with patch('auto_release.api', side_effect=[run, jobs, checks]):
            with self.assertRaisesRegex(ValueError, 'Package checks'):
                verify_proof('EKGF/grapharch', 42, 'a' * 40)

    def test_release_proof_must_preserve_the_portability_dependency_check(self):
        jobs = dict(jobs=[dict(name=name, conclusion='success', steps=[]) for name in REQUIRED_JOBS])
        checks = dict(workflow_runs=[dict(name=name, conclusion='success', id=index, event='push')
                                    for index, name in enumerate(('Check Commits', 'Package checks'))])
        with patch('auto_release.api', side_effect=[self.run_record(), jobs, checks]):
            with self.assertRaisesRegex(ValueError, 'portable release dependency'):
                verify_proof('EKGF/grapharch', 42, 'a' * 40)

    def test_docs_only_success_cannot_reuse_full_source_proof(self):
        jobs = dict(jobs=[dict(name='scope', conclusion='success')])
        with patch('auto_release.api', side_effect=[self.run_record(), jobs]):
            with self.assertRaisesRegex(ValueError, 'full candidate of main'):
                verify_proof('EKGF/grapharch', 42, 'a' * 40)

    def test_release_metadata_is_decoded_as_utf8_on_every_platform(self):
        # The ontology file carries non-ASCII text; Windows' locale codec cannot decode it.
        with patch('auto_release.subprocess.check_output', return_value='{}') as run:
            git('show', 'HEAD:crates/grapharch-core/ontology/publication.ttl')
            api('repos/EKGF/grapharch')
        for call in run.call_args_list:
            self.assertEqual(call.kwargs.get('encoding'), 'utf-8')


if __name__ == '__main__':
    unittest.main()
