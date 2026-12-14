"""Publish every workspace crate to crates.io in dependency order.

The checked source is never compiled again. A rerun after a partial
publication resumes: a crate whose byte-identical version is already
published is skipped, while different bytes under the same version fail the
release. Each crate waits until its dependencies are visible on crates.io,
and a rate-limited publication waits until the registry's stated retry time
within a bounded budget.
"""
from datetime import datetime, timezone
from email.utils import parsedate_to_datetime
import json
from pathlib import Path
import re
import subprocess
import sys
import time

from distribute import version
from registry_state import crate_published

# bounded: crates.io lets a new crate wait at most ten minutes per publication
# after its burst; a release that needs longer fails instead of hanging.
RATE_LIMIT_BUDGET = 5 * 60 * 60
VISIBILITY_TIMEOUT = 10 * 60
RETRY = re.compile(r'try again after (.+? GMT)')


def publication_order(metadata):
    """Workspace members, each after every member it depends on."""
    members = {package['name']: package for package in metadata['packages']
               if package['id'] in metadata['workspace_members']}
    needs = {name: {d['name'] for d in package['dependencies'] if d['name'] in members}
             for name, package in members.items()}
    order, done = [], set()
    while len(order) < len(members):
        ready = sorted(name for name in members if name not in done and needs[name] <= done)
        if not ready:
            raise ValueError('workspace crates depend on one another in a cycle')
        order.extend(ready)
        done.update(ready)
    return order


def archive(name, release):
    subprocess.run(['cargo', 'package', '--locked', '--package', name, '--no-verify'], check=True)
    return Path('target/package') / f'{name}-{release}.crate'


def await_visible(name, release, crate):
    deadline = time.monotonic() + VISIBILITY_TIMEOUT
    while not crate_published(name, release, crate):
        if time.monotonic() > deadline:
            raise TimeoutError(f'{name} {release} did not appear on crates.io')
        time.sleep(10)


def publish(name, release, budget):
    """Publish one crate, waiting out rate limits; return the remaining budget."""
    while True:
        result = subprocess.run(['cargo', 'publish', '--locked', '--package', name, '--no-verify'],
                                capture_output=True, text=True)
        sys.stdout.write(result.stdout)
        sys.stderr.write(result.stderr)
        if result.returncode == 0:
            return budget
        retry = RETRY.search(result.stderr)
        if '429' not in result.stderr or retry is None:
            raise subprocess.CalledProcessError(result.returncode, result.args)
        wait = max(0.0, (parsedate_to_datetime(retry.group(1))
                         - datetime.now(timezone.utc)).total_seconds()) + 5
        if wait > budget:
            raise TimeoutError(f'crates.io rate limit for {name} exceeds the release budget')
        print(f'crates.io rate limit: waiting {wait:.0f} s before publishing {name}', flush=True)
        time.sleep(wait)
        budget -= wait


def main():
    release = version()
    metadata = json.loads(subprocess.check_output(
        ['cargo', 'metadata', '--locked', '--format-version', '1', '--no-deps'], text=True))
    budget = RATE_LIMIT_BUDGET
    for name in publication_order(metadata):
        crate = archive(name, release)
        if crate_published(name, release, crate):
            print(f'Already published identical crates.io source archive of {name} {release}')
            continue
        budget = publish(name, release, budget)
        await_visible(name, release, crate)


if __name__ == '__main__':
    main()
