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


def eligible(run, jobs, repository):
    return (run['event'] == 'push' and run['head_branch'] == 'main'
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
        raise ValueError('release requires the exact successful full main-push candidate')
    compiler = next(job for job in jobs if job['name'] == 'Compile the Linux candidate once')
    if not any(step['name'] == 'Verify portable release dependency graphs' and step['conclusion'] == 'success'
               for step in compiler.get('steps', [])):
        raise ValueError('release proof must include the portable release dependency guard')
    checks = api(f'repos/{repository}/actions/runs?head_sha={source}&event=push&per_page=100')['workflow_runs']
    for name in REQUIRED_PUSH_CHECKS:
        matching = [item for item in checks if item['name'] == name]
        if not matching or max(matching, key=lambda item: item['id'])['conclusion'] != 'success':
            raise ValueError(f'release requires successful {name} for the same source')


def newest_candidate(repository):
    """The Rust CI run to release without being told one: that of the newest
    commit of main, or the one that a reservation names which was not released
    yet. None when the newest commit is a release that is out already."""
    subprocess.run(['git', 'fetch', 'origin', 'main', '--tags'], check=True)
    head = git('rev-parse', 'origin/main')
    reserved = re.findall(r'^GraphArch-Release-Run: (\d+)$', git('show', '-s', '--format=%B', head), re.MULTILINE)
    if reserved:
        version = manifest_version(git('show', f'{head}:Cargo.toml'))
        return None if f'v{version}' in released_tags(repository) else int(reserved[0])
    # bounded: one page of the runs of one commit.
    runs = api(f'repos/{repository}/actions/workflows/rust-ci.yml/runs'
               f'?head_sha={head}&event=push&per_page=100')['workflow_runs']
    verified = [run['id'] for run in runs if run['conclusion'] == 'success']
    if not verified:
        states = ', '.join(sorted({run['conclusion'] or run['status'] for run in runs})) or 'no run'
        raise ValueError(f'Rust CI has not verified {head}, the newest commit of main ({states}); '
                         'start this workflow again when it has')
    return max(verified)


def prepare(repository, run_id, output):
    if run_id is None:
        run_id = newest_candidate(repository)
        if run_id is None:
            print('The newest commit of main is released already; nothing to release')
            return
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
        print('Superseded candidate: main advanced; no release reserved')
        return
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
