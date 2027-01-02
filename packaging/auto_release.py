"""Reserve the next patch release from a fully verified, current main push.

Rust CI verifies a push on Linux. Windows and macOS are tested after the
reservation, by the release workflow, which publishes nothing when they fail.
"""
import argparse
import json
import os
from pathlib import Path
import re
import subprocess
import time
from signed_commit import create as create_signed_commit
from superseded import released_tags
from workspace_manifest import bump_lockfile, bump_manifest, manifest_version, member_names

REQUIRED_JOBS = {
    'scope', 'Compile the Linux candidate once',
    'Linux source tests (1/3)', 'Linux source tests (2/3)', 'Linux source tests (3/3)',
    'Verify showcases and publish documentation',
    'pages-deploy',
}
FILES = ('Cargo.toml', 'Cargo.lock', 'npm/package.json',
         'crates/grapharch-core/ontology/publication.ttl')


def git(*args):
    return subprocess.check_output(['git', *args], text=True, encoding='utf-8').strip()


def api(path):
    return json.loads(subprocess.check_output(['gh', 'api', path], text=True, encoding='utf-8'))


# A push, or a run that a release started for a commit that never got one.
# Both run the workflow file of main at the commit itself.
VERIFYING_EVENTS = ('push', 'workflow_dispatch')


def eligible(run, jobs, repository):
    return (run['event'] in VERIFYING_EVENTS and run['head_branch'] == 'main'
            and run['conclusion'] == 'success'
            and run['path'] == '.github/workflows/rust-ci.yml'
            and run['head_repository']['full_name'].lower() == repository.lower()
            and re.fullmatch('[a-f0-9]{40}', run['head_sha']) is not None
            and REQUIRED_JOBS <= {j['name'] for j in jobs if j['conclusion'] == 'success'})


def next_version(current, tags):
    source = tuple(map(int, current.split('.')))
    published = []
    for tag in tags:
        if re.fullmatch(r'v\d+\.\d+\.\d+', tag):
            published.append(tuple(map(int, tag[1:].split('.'))))
    if published and max(published)[0] != source[0]:
        raise ValueError('published major differs from source; explicit review required')
    if not published and source[0] != 0:
        raise ValueError('initial major release requires explicit review')
    versions = [source, *published]
    major, minor, patch = max(versions)
    if major != versions[0][0]:
        raise ValueError('published major differs from source; explicit review required')
    # Every release is a patch bump, including breaking changes.
    return f'{major}.{minor}.{patch + 1}'


def reject_bump_signal(message):
    """Releases are always patch bumps; a bump trailer is a mistake, not a request."""
    if any(line.startswith('GraphArch-Release-Bump:') for line in message.splitlines()):
        raise ValueError('releases are always patch bumps; remove the GraphArch-Release-Bump trailer')


# Workflows whose successful push run on the exact source commit authorizes a
# release. Each must therefore run on every main push.
REQUIRED_PUSH_CHECKS = ('Check Commits', 'Package checks')


def verify_proof(repository, run_id, source):
    run = api(f'repos/{repository}/actions/runs/{run_id}')
    jobs = api(f'repos/{repository}/actions/runs/{run_id}/jobs?per_page=100')['jobs']
    if not eligible(run, jobs, repository) or run['head_sha'] != source:
        raise ValueError('release requires the exact successful full candidate of main')
    compiler = next(job for job in jobs if job['name'] == 'Compile the Linux candidate once')
    if not any(step['name'] == 'Verify portable release dependency graphs' and step['conclusion'] == 'success'
               for step in compiler.get('steps', [])):
        raise ValueError('release proof must include the portable release dependency guard')
    checks = api(f'repos/{repository}/actions/runs?head_sha={source}&branch=main&per_page=100')['workflow_runs']
    for name in REQUIRED_PUSH_CHECKS:
        matching = [item for item in checks if item['name'] == name and item['event'] in VERIFYING_EVENTS]
        if not matching or max(matching, key=lambda item: item['id'])['conclusion'] != 'success':
            raise ValueError(f'release requires successful {name} for the same source')


class MainChecks:
    """The checks of one commit of main that a release requires: started when
    the commit never got them, awaited while they run.

    A merge that GitHub makes with the token of a workflow, as for an update
    by Dependabot, starts no workflow, so its commit is tested by nobody until
    a release asks for it here.
    """
    WORKFLOWS = {'Rust CI': 'rust-ci.yml', 'Check Commits': 'check-commits.yml',
                 'Package checks': 'package-checks.yml'}
    LIMIT = 90 * 60
    INTERVAL = 60

    def __init__(self, repository, head):
        self.repository, self.head = repository, head
        self.started, self.pending = set(), []

    def runs(self, workflow):
        # bounded: one page of the runs of one workflow for one commit.
        runs = api(f'repos/{self.repository}/actions/workflows/{workflow}/runs'
                   f'?head_sha={self.head}&branch=main&per_page=100')['workflow_runs']
        return [run for run in runs if run['event'] in VERIFYING_EVENTS]

    def state(self, workflow):
        """('verified', run), ('running', None), ('failed', conclusions) or ('missing', None)."""
        runs = self.runs(workflow)
        verified = [run['id'] for run in runs if run['conclusion'] == 'success']
        if verified:
            return 'verified', max(verified)
        if any(run['status'] != 'completed' for run in runs):
            return 'running', None
        if runs:
            return 'failed', ', '.join(sorted({run['conclusion'] for run in runs}))
        return 'missing', None

    def start(self, workflow):
        subprocess.run(['gh', 'workflow', 'run', workflow, '--repo', self.repository, '--ref', 'main'], check=True)
        self.started.add(workflow)
        print(f'Started {workflow} for {self.head}: it had no run', flush=True)

    def round(self):
        """One look at the checks: the Rust CI run once every check passed, else
        None. Missing checks are started. A failed check raises `Unverified`."""
        states = {name: self.state(workflow) for name, workflow in self.WORKFLOWS.items()}
        failed = {name: detail for name, (state, detail) in states.items() if state == 'failed'}
        if failed:
            raise Unverified(f'{self.head}, the newest commit of main, is not verified: ' + '; '.join(
                f'{name} concluded {detail}' for name, detail in sorted(failed.items())))
        if all(state == 'verified' for state, _ in states.values()):
            return states['Rust CI'][1]
        for name, (state, _) in states.items():
            workflow = self.WORKFLOWS[name]
            # A started run takes a moment to be listed; it is not started twice.
            if state == 'missing' and workflow not in self.started:
                self.start(workflow)
        self.pending = sorted(name for name, (state, _) in states.items() if state != 'verified')
        return None


class Unverified(ValueError):
    """A check of the newest commit of main failed."""


def newest_of_main():
    subprocess.run(['git', 'fetch', 'origin', 'main', '--tags'], check=True)
    return git('rev-parse', 'origin/main')


def newest_candidate(repository, sleep=time.sleep):
    """The Rust CI run to release without being told one: that of the newest
    commit of main, or the one that a reservation names which was not released
    yet. None when the newest commit is a release that is out already.

    It waits for the checks of that commit. When main advances meanwhile, it
    goes on with the new newest commit: the checks that it starts are those of
    the newest commit, and a newer push cancels the waiting Rust CI run of an
    older one, which is no failure. All of it within one limit.
    """
    waited, moves, checks = 0, 0, None
    while True:
        head = newest_of_main()
        reserved = re.findall(r'^GraphArch-Release-Run: (\d+)$', git('show', '-s', '--format=%B', head), re.MULTILINE)
        if reserved:
            version = manifest_version(git('show', f'{head}:Cargo.toml'))
            return None if f'v{version}' in released_tags(repository) else int(reserved[0])
        if checks is None or checks.head != head:
            if checks is not None:
                moves += 1
                print(f'main advanced from {checks.head} to {head}; going on with the newest commit', flush=True)
            checks = MainChecks(repository, head)
        try:
            run = checks.round()
        except Unverified:
            # A check that a newer push cancelled did not fail.
            if newest_of_main() != head:
                continue
            raise
        if run is not None:
            return run
        if waited >= MainChecks.LIMIT:
            moved = f'; main advanced meanwhile (moves: {moves})' if moves else ''
            raise ValueError(f'the checks of {head} did not finish within {MainChecks.LIMIT // 60} minutes: '
                             + ', '.join(checks.pending) + moved + '; start this workflow again when they have')
        sleep(MainChecks.INTERVAL)
        waited += MainChecks.INTERVAL


ATTEMPTS = 3


def prepare(repository, run_id, output, sleep=time.sleep):
    """Reserve the release of the given run, or of the newest commit of main."""
    if run_id is not None:
        if not reserve(repository, run_id, output):
            print('Superseded candidate: main advanced; no release reserved')
        return
    for _ in range(ATTEMPTS):
        run_id = newest_candidate(repository, sleep)
        if run_id is None:
            print('The newest commit of main is released already; nothing to release')
            return
        if reserve(repository, run_id, output):
            return
        print('main advanced just before the reservation; taking its newest commit', flush=True)
    raise ValueError(f'main advanced before each of {ATTEMPTS} reservations, so nothing is reserved; '
                     'start this workflow again')


def reserve(repository, run_id, output):
    """Reserve the release of `run_id`. False when main advanced past its commit."""
    run = api(f'repos/{repository}/actions/runs/{run_id}')
    source = run['head_sha']
    verify_proof(repository, run_id, source)
    subprocess.run(['git', 'fetch', 'origin', 'main', '--tags'], check=True)
    reject_bump_signal(git('show', '-s', '--format=%B', source))
    main = git('rev-parse', 'origin/main')
    message = git('show', '-s', '--format=%B', main)
    marker = f'GraphArch-Release-Source: {source}'
    reservations = []
    tags = git('tag', '--list', 'v*').splitlines()
    if len(tags) > 4096:
        raise ValueError('release tag inventory exceeds bounded review budget')
    for tag in tags:
        if re.fullmatch(r'v\d+\.\d+\.\d+', tag):
            revision = git('rev-parse', f'{tag}^{{commit}}')
            if marker in git('show', '-s', '--format=%B', revision).splitlines():
                reservations.append(revision)
    if len(reservations) > 1:
        raise ValueError('source has conflicting release reservations')
    if reservations:
        main = reservations[0]
        message = git('show', '-s', '--format=%B', main)
    if marker in message.splitlines():
        # A retry resumes the same immutable reservation, never bumps again.
        subprocess.run(['git', 'checkout', '--detach', main], check=True)
        version = manifest_version(Path('Cargo.toml').read_text(encoding='utf-8'))
        if git('rev-parse', f'v{version}^{{commit}}') != main:
            raise ValueError('release reservation tag differs from its commit')
        revision = main
    elif main != source:
        return False
    else:
        subprocess.run(['git', 'checkout', '--detach', source], check=True)
        manifest = Path('Cargo.toml')
        current = manifest_version(manifest.read_text(encoding='utf-8'))
        version = next_version(current, git('tag', '--list', 'v*').splitlines())
        # One workspace version: every member crate and exact sibling pin moves together.
        manifest.write_text(bump_manifest(manifest.read_text(encoding='utf-8'), current, version),
                            encoding='utf-8')
        lock = Path('Cargo.lock')
        lock.write_text(bump_lockfile(lock.read_text(encoding='utf-8'), member_names('.'), current, version),
                        encoding='utf-8')
        subprocess.run(['python3', '-B', 'packaging/distribute.py', 'sync-version'], check=True)
        changed = git('diff', '--name-only').splitlines()
        if set(changed) != set(FILES):
            raise ValueError('release preparation changed files beyond version metadata')
        revision = create_signed_commit(repository, source, FILES,
                                        f'chore(release): publish {version} [skip ci]',
                                        f'{marker}\nGraphArch-Release-Run: {run_id}')
        subprocess.run(['git', '-c', 'user.name=github-actions[bot]', '-c',
                        'user.email=41898282+github-actions[bot]@users.noreply.github.com',
                        'tag', '-a', f'v{version}', '-m', f'GraphArch {version}; verified source {source}'], check=True)
        # GITHUB_TOKEN pushes deliberately do not trigger another push workflow.
        # Atomic compare-and-swap rejects a racing main push without rewriting it.
        subprocess.run(['git', 'push', '--atomic', 'origin', 'HEAD:refs/heads/main',
                        f'refs/tags/v{version}'], check=True)
    with output.open('a', encoding='utf-8') as stream:
        stream.write(f'revision={revision}\nsource={source}\nrun={run_id}\nversion={version}\nready=true\n')
    return True


def verify_release(repository, run_id, revision, source):
    verify_proof(repository, run_id, source)
    if git('rev-parse', 'HEAD') != revision or git('rev-parse', 'HEAD^') != source:
        raise ValueError('release checkout must be the verified source plus one metadata commit')
    message = git('show', '-s', '--format=%B')
    if f'GraphArch-Release-Source: {source}' not in message.splitlines():
        raise ValueError('release source trailer missing')
    changed = set(git('diff', '--name-only', source, revision).splitlines())
    if changed != set(FILES):
        raise ValueError('release differs from verified code beyond version metadata')
    old = manifest_version(git('show', f'{source}:Cargo.toml'))
    new = manifest_version(Path('Cargo.toml').read_text(encoding='utf-8'))
    if new.split('.')[0] != old.split('.')[0] or tuple(map(int, new.split('.'))) <= tuple(map(int, old.split('.'))):
        raise ValueError('release cannot automatically change major or decrease version')
    if new.split('.')[2] == '0':
        raise ValueError('releases are always patch bumps; a .0 version is a minor or major bump')
    # Compare metadata semantics too: arbitrary edits inside allowed files are forbidden.
    for name in FILES:
        before = git('show', f'{source}:{name}')
        after = Path(name).read_text(encoding='utf-8').strip()
        if name == 'npm/package.json':
            a, b = json.loads(before), json.loads(after)
            a['version'] = new
            a['optionalDependencies'] = {key: new for key in a['optionalDependencies']}
            valid = a == b
        elif name == 'Cargo.lock':
            valid = bump_lockfile(before, member_names('.'), old, new) == after
        elif name == 'Cargo.toml':
            valid = bump_manifest(before, old, new) == after
        else:
            valid = before.replace(f'grapharch/{old}>', f'grapharch/{new}>').replace(
                f'owl:versionInfo "{old}', f'owl:versionInfo "{new}') == after
        if not valid:
            raise ValueError(f'release changed non-version content: {name}')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('command', choices=('prepare', 'verify'))
    parser.add_argument('--run', type=int, help='for prepare: the run of the newest commit of main when left out')
    parser.add_argument('--repository', default=os.environ.get('GITHUB_REPOSITORY'))
    parser.add_argument('--revision')
    parser.add_argument('--source')
    args = parser.parse_args()
    if args.command == 'prepare':
        prepare(args.repository, args.run, Path(os.environ['GITHUB_OUTPUT']))
    elif args.run is None:
        parser.error('verify requires --run')
    else:
        verify_release(args.repository, args.run, args.revision, args.source)


if __name__ == '__main__':
    main()
