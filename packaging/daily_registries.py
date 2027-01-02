"""Choose what the daily run publishes to PyPI and crates.io.

A release run starts this when it is done, also when it had nothing new to
release. A registry that has the newest GitHub release completely gets
nothing, so a publication that failed halfway is finished by the next run.
"""
import argparse
import os
from pathlib import Path
import re
import subprocess

from artifact_proof import api, jobs_for_run, validate_run
from distribute import PLATFORMS
from registry_state import read_json
from superseded import newest, released_tags

# Published last, because it depends on every other crate of the workspace.
LAST_CRATE = 'grapharch'


def release_source(message):
    """The verified source commit that a release commit names."""
    sources = re.findall(r'^GraphArch-Release-Source: ([a-f0-9]{40})$', message, re.MULTILINE)
    if len(sources) != 1:
        raise ValueError('the release commit must name one verified source')
    return sources[0]


def pypi_complete(metadata):
    """Whether PyPI has a wheel for every platform."""
    return metadata is not None and len(metadata['urls']) >= len(PLATFORMS)


def missing(version):
    """The registries that do not have all of `version` yet."""
    return {
        'pypi': not pypi_complete(read_json(f'https://pypi.org/pypi/grapharch/{version}/json')),
        'crates': read_json(f'https://crates.io/api/v1/crates/{LAST_CRATE}/{version}') is None,
    }


def producer(repository, source, revision):
    """The run that built and released the artifacts of `source` as the release
    commit `revision`. It was started at `source`, or at `revision` when it
    finished what an earlier run had reserved."""
    # bounded: one page of the runs of each of two commits.
    runs = [run for commit in (source, revision)
            for run in api(f'repos/{repository}/actions/workflows/automatic-release.yml/runs'
                           f'?head_sha={commit}&per_page=100')['workflow_runs']]
    refusals = []
    for run in sorted(runs, key=lambda run: run['id'], reverse=True):
        try:
            validate_run(run, jobs_for_run(repository, run['id']), repository, source, revision)
        except ValueError as error:
            refusals.append(f'{run["id"]}: {error}')
            continue
        return run['id']
    raise ValueError(f'no run built and released the artifacts of {source}: {refusals}')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--repository', required=True)
    args = parser.parse_args()
    version = newest(released_tags(args.repository))
    if version is None:
        raise ValueError('there is no GitHub release to publish')
    wanted = missing(version)
    outputs = {'version': version, **{name: str(value).lower() for name, value in wanted.items()}}
    if any(wanted.values()):
        commit = f'v{version}^{{commit}}'
        outputs['revision'] = subprocess.check_output(['git', 'rev-parse', commit], text=True).strip()
    if wanted['pypi']:
        source = release_source(subprocess.check_output(['git', 'show', '-s', '--format=%B', commit], text=True))
        outputs['producer'] = producer(args.repository, source, outputs['revision'])
    lines = [f'{name}={value}' for name, value in outputs.items()]
    print('\n'.join(lines))
    with Path(os.environ['GITHUB_OUTPUT']).open('a', encoding='utf-8') as stream:
        stream.write('\n'.join(lines) + '\n')


if __name__ == '__main__':
    main()
