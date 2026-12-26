"""Stop an older release before it publishes behind a newer one.

A retried run keeps the version it reserved. Published after a newer version it
would move npm's `latest` back, or be refused halfway. The newer version contains
the same changes, so the older one stops.

The GitHub release stops once a newer version is reserved: release builds run one
at a time, so a newer reservation means that this run was retried. A registry
stops once a newer version is released: the next version is normally reserved
while the registries are still publishing this one.
"""
import argparse
import json
import re
import subprocess
import sys


class Version(tuple):
    """A stable release version, ordered by its numbers."""

    @classmethod
    def parse(cls, text):
        match = re.fullmatch(r'v?(\d+)\.(\d+)\.(\d+)', text)
        return cls(int(part) for part in match.groups()) if match else None

    def __str__(self):
        return '.'.join(map(str, self))


def newest(names):
    """The newest stable version among tag names, if any."""
    return max(filter(None, map(Version.parse, names)), default=None)


def reserved_tags():
    listing = subprocess.check_output(['git', 'ls-remote', '--tags', '--refs', 'origin'], text=True)
    return [line.rsplit('refs/tags/', 1)[1] for line in listing.splitlines()]


def released_tags(repository):
    # bounded: the newest page, which holds the latest release.
    releases = json.loads(subprocess.check_output(
        ['gh', 'api', f'repos/{repository}/releases?per_page=100'], text=True))
    return [release['tag_name'] for release in releases if not release['draft']]


def refusal(version, tags, state):
    """Why `version` may not be published now, or None."""
    current = Version.parse(version)
    if current is None:
        raise ValueError(f'not a release version: {version}')
    latest = newest(tags)
    if latest is None or latest <= current:
        return None
    return (f'GraphArch {current} is superseded: {latest} is already {state}. '
            'Nothing was published by this job, and no retry is needed.')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--version', required=True)
    parser.add_argument('--by', required=True, choices=('reservation', 'release'))
    parser.add_argument('--repository', required=True)
    args = parser.parse_args()
    if args.by == 'reservation':
        reason = refusal(args.version, reserved_tags(), 'reserved')
    else:
        reason = refusal(args.version, released_tags(args.repository), 'released')
    if reason:
        print(f'::error title=Superseded release::{reason}')
        sys.exit(1)
    print(f'GraphArch {args.version} is the newest version')


if __name__ == '__main__':
    main()
