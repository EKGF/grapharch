"""Only release and main CI attempts that failed for want of a hosted runner are re-run, a bounded number of times."""
import re
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parents[1]))
from runner_retry import ACQUISITION_FAILURE, MAX_ATTEMPTS, Attempt

ROOT = Path(__file__).resolve().parents[2]
ARM64 = 'distribute / binaries (aarch64-apple-darwin, darwin-arm64, darwin, arm64, macos-15, off)'


def run(attempt=1, conclusion='failure'):
    return {'path': '.github/workflows/automatic-release.yml', 'head_branch': 'main',
            'status': 'completed', 'conclusion': conclusion, 'run_attempt': attempt}


def unacquired(job_id=134902875235):
    # Shape of job 134902875235, run 44333024358 attempt 1 (v0.2.30).
    return {'id': job_id, 'name': ARM64, 'status': 'completed', 'conclusion': 'cancelled',
            'runner_id': 0, 'runner_name': '', 'steps': []}


def jobs(*extra):
    return [{'id': 1, 'name': 'reserve', 'status': 'completed', 'conclusion': 'success',
             'runner_id': 7, 'runner_name': 'GitHub Actions 7', 'steps': [{}]},
            unacquired(),
            {'id': 3, 'name': 'distribute / assemble', 'status': 'completed', 'conclusion': 'skipped',
             'runner_id': 0, 'runner_name': '', 'steps': []}, *extra]


ACQUISITION_NOTES = [{'annotation_level': 'failure', 'message': ACQUISITION_FAILURE},
                     {'annotation_level': 'notice', 'message': 'Due to capacity constraints, jobs targeting '
                      'macOS arm64 runners may experience longer queue times.'}]


HEAD = '1' * 40
MACOS = 'Platform tests (macos-latest)'


def ci_run(attempt=1, **changed):
    return dict(run(attempt), path='.github/workflows/rust-ci.yml', event='push', head_sha=HEAD, **changed)


def ci_jobs(*extra):
    # Shape of job 159956245693, run 51739860322 attempt 1.
    return [{'id': 1, 'name': 'Platform tests (windows-latest)', 'status': 'completed', 'conclusion': 'success',
             'runner_id': 7, 'runner_name': 'GitHub Actions 7', 'steps': [{}]},
            dict(unacquired(), name=MACOS), *extra]


def not_asked():
    raise AssertionError('the newest commit is only looked up for a run that would be re-run')


def notes(mapping):
    return lambda job: mapping.get(job, [])


class RunnerRetry(unittest.TestCase):
    def test_unacquired_macos_runner_is_retried(self):
        retry, reason = Attempt(run(), jobs(), notes({134902875235: ACQUISITION_NOTES}), not_asked).decision()
        self.assertTrue(retry)
        self.assertIn(ARM64, reason)

    def test_retries_are_bounded(self):
        for attempt in range(1, MAX_ATTEMPTS):
            self.assertTrue(Attempt(run(attempt), jobs(), notes({134902875235: ACQUISITION_NOTES}), not_asked).decision()[0])
        retry, reason = Attempt(run(MAX_ATTEMPTS), jobs(), notes({134902875235: ACQUISITION_NOTES}), not_asked).decision()
        self.assertFalse(retry)
        self.assertIn('limit', reason)

    def test_real_build_failure_is_never_retried(self):
        failed = {'id': 4, 'name': 'distribute / binaries (x86_64-unknown-linux-gnu, ...)', 'status': 'completed',
                  'conclusion': 'failure', 'runner_id': 9, 'runner_name': 'GitHub Actions 9', 'steps': [{}]}
        retry, reason = Attempt(run(), jobs(failed), notes({134902875235: ACQUISITION_NOTES}), not_asked).decision()
        self.assertFalse(retry)
        self.assertIn('x86_64-unknown-linux-gnu', reason)

    def test_acquisition_is_proved_by_github_annotation_not_by_job_shape(self):
        # An unstarted cancelled job without GitHub's annotation (e.g. a manual cancel) is not retried.
        self.assertFalse(Attempt(run(), jobs(), notes({}), not_asked).decision()[0])
        notice_only = {134902875235: ACQUISITION_NOTES[1:]}
        self.assertFalse(Attempt(run(), jobs(), notes(notice_only), not_asked).decision()[0])

    def test_a_job_that_started_is_not_an_acquisition_failure(self):
        started = dict(unacquired(), runner_id=5, runner_name='GitHub Actions 5', steps=[{}])
        self.assertFalse(Attempt(run(), [started], notes({134902875235: ACQUISITION_NOTES}), not_asked).decision()[0])

    def test_cancelled_or_successful_runs_and_other_workflows_are_ignored(self):
        lookup = notes({134902875235: ACQUISITION_NOTES})
        for conclusion in ('success', 'cancelled'):
            self.assertFalse(Attempt(run(conclusion=conclusion), jobs(), lookup, not_asked).decision()[0])
        other = dict(run(), path='.github/workflows/distribute.yml')
        self.assertFalse(Attempt(other, jobs(), lookup, not_asked).decision()[0])
        branch = dict(run(), head_branch='feature')
        self.assertFalse(Attempt(branch, jobs(), lookup, not_asked).decision()[0])

    def test_ci_of_the_newest_commit_on_main_is_retried_a_bounded_number_of_times(self):
        lookup = notes({134902875235: ACQUISITION_NOTES})
        for attempt in range(1, MAX_ATTEMPTS):
            retry, reason = Attempt(ci_run(attempt), ci_jobs(), lookup, lambda: HEAD).decision()
            self.assertTrue(retry)
            self.assertIn(MACOS, reason)
        retry, reason = Attempt(ci_run(MAX_ATTEMPTS), ci_jobs(), lookup, not_asked).decision()
        self.assertFalse(retry)
        self.assertIn('limit', reason)

    def test_ci_of_an_older_commit_is_not_retried(self):
        lookup = notes({134902875235: ACQUISITION_NOTES})
        retry, reason = Attempt(ci_run(), ci_jobs(), lookup, lambda: '2' * 40).decision()
        self.assertFalse(retry)
        self.assertIn('newest', reason)

    def test_ci_that_is_not_a_push_to_main_is_not_retried(self):
        lookup = notes({134902875235: ACQUISITION_NOTES})
        for changed in ({'event': 'pull_request'}, {'event': 'workflow_dispatch'}, {'head_branch': 'feature/x'}):
            other = {**ci_run(), **changed}
            self.assertFalse(Attempt(other, ci_jobs(), lookup, not_asked).decision()[0], changed)

    def test_ci_with_a_job_that_started_or_failed_otherwise_is_not_retried(self):
        lookup = notes({134902875235: ACQUISITION_NOTES})
        failed = {'id': 4, 'name': 'Linux source tests (1/3)', 'status': 'completed', 'conclusion': 'failure',
                  'runner_id': 9, 'runner_name': 'GitHub Actions 9', 'steps': [{}]}
        for other in (failed, dict(failed, conclusion='cancelled'), dict(failed, conclusion='timed_out')):
            retry, reason = Attempt(ci_run(), ci_jobs(other), lookup, not_asked).decision()
            self.assertFalse(retry)
            self.assertIn('Linux source tests (1/3)', reason)
        self.assertFalse(Attempt(ci_run(), ci_jobs(), notes({}), not_asked).decision()[0])
        for conclusion in ('success', 'cancelled'):
            concluded = {**ci_run(), 'conclusion': conclusion}
            self.assertFalse(Attempt(concluded, ci_jobs(), lookup, not_asked).decision()[0])

    def test_a_release_does_not_have_to_be_of_the_newest_commit(self):
        lookup = notes({134902875235: ACQUISITION_NOTES})
        self.assertTrue(Attempt(run(), jobs(), lookup, not_asked).decision()[0])

    def test_retry_workflow_is_a_bounded_trusted_follow_up_of_the_release(self):
        workflow = (ROOT / '.github/workflows/release-runner-retry.yml').read_text(encoding='utf-8')
        self.assertIn("workflows: ['Automatic release', 'Rust CI']", workflow)
        self.assertIn('types: [completed]', workflow)
        self.assertIn(f'github.event.workflow_run.run_attempt < {MAX_ATTEMPTS}', workflow)
        self.assertIn("github.event.workflow_run.conclusion == 'failure'", workflow)
        self.assertNotIn('workflow_run.name', workflow)
        self.assertIn("startsWith(github.event.workflow_run.path, '.github/workflows/automatic-release.yml') || "
                      "github.event.workflow_run.event == 'push'", workflow)
        self.assertIn('ref: main', workflow)
        self.assertIn('packaging/runner_retry.py --run "$FAILED_RUN" --attempt "$FAILED_ATTEMPT"', workflow)
        self.assertRegex(workflow, r'(?m)^permissions:\n  contents: read\n')
        self.assertRegex(workflow, r'      actions: write\n      checks: read\n')
        self.assertNotIn('pull_request', workflow)
        self.assertNotRegex(workflow, r'set -e|contents: write|id-token')
        release = (ROOT / '.github/workflows/automatic-release.yml').read_text(encoding='utf-8')
        self.assertIn('name: Automatic release\n', release)
        ci = (ROOT / '.github/workflows/rust-ci.yml').read_text(encoding='utf-8')
        self.assertTrue(ci.startswith('name: Rust CI\n'))
        # The released run itself does not re-run anything; GitHub cannot re-run an in-progress run.
        self.assertNotIn('gh run rerun', release)
        script = (ROOT / 'packaging/runner_retry.py').read_text(encoding='utf-8')
        self.assertEqual(len(re.findall(r"'gh', 'run', 'rerun'", script)), 1)
        self.assertIn("'--failed'", script)


if __name__ == '__main__':
    unittest.main()
