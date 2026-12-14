"""Resolve the latest published GraphArch on every invocation.

The Action implementation may advance ahead of the binary release. Resolve the
latest completed release independently, then bind its version to its exact tag
commit for the installer's checksum and provenance verification. An explicit
source revision is reserved for testing an unreleased local Action checkout.
"""
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tomllib
import urllib.request

from source_action import validate_checkout
from workspace_manifest import manifest_version

API = 'https://api.github.com/repos/EKGF/grapharch/'
MAX_METADATA_BYTES = 1024 * 1024


def exact_commit(value, name):
    if not isinstance(value, str) or not re.fullmatch(r'[a-f0-9]{40}', value) or value == '0' * 40:
        raise ValueError(f'{name} must be an exact nonzero lowercase Git SHA')
    return value


def exact_version(value, name):
    if not isinstance(value, str) or not re.fullmatch(r'\d+\.\d+\.\d+', value):
        raise ValueError(f'{name} must be an exact MAJOR.MINOR.PATCH release without v')
    return value


def github_json(path):
    headers = {'Accept': 'application/vnd.github+json', 'User-Agent': 'GraphArch-Action'}
    token = os.environ.get('GRAPHARCH_GITHUB_TOKEN', '')
    if token:
        headers['Authorization'] = f'Bearer {token}'
    request = urllib.request.Request(API + path, headers=headers)
    with urllib.request.urlopen(request, timeout=30) as response:
        body = response.read(MAX_METADATA_BYTES + 1)
    if len(body) > MAX_METADATA_BYTES:
        raise ValueError('GitHub release metadata exceeds its one-MiB bound')
    data = json.loads(body)
    if not isinstance(data, dict):
        raise ValueError('GitHub release metadata must be an object')
    return data


class ActionCheckout:
    """The local source checkout used only for an explicit CI source build."""

    def __init__(self, path):
        self.path = Path(path)

    @classmethod
    def from_environment(cls):
        # The action lives in .github/actions/grapharch; this script's checkout is the root.
        return cls(Path(__file__).resolve().parents[1])

    def version(self):
        return exact_version(manifest_version((self.path / 'Cargo.toml').read_text(encoding='utf-8')), 'the action checkout Cargo.toml version')

    def require_commit(self, revision):
        validate_checkout(self.path, revision)


class EngineSelection:
    """The latest published release, or an explicitly requested CI source build."""

    RELEASE = 'release'
    SOURCE = 'source'

    def __init__(self, kind, version, revision):
        self.kind = kind
        self.version = version
        self.revision = revision

    @classmethod
    def resolve(cls, source_revision, checkout):
        if source_revision:
            revision = exact_commit(source_revision, 'source-revision')
            checkout.require_commit(revision)
            return cls(cls.SOURCE, checkout.version(), revision)
        release = github_json('releases/latest')
        if release.get('draft') is not False or release.get('prerelease') is not False:
            raise ValueError('latest GraphArch release must be published and stable')
        tag = release.get('tag_name', '')
        if not isinstance(tag, str) or not tag.startswith('v'):
            raise ValueError('latest GraphArch release must have a vMAJOR.MINOR.PATCH tag')
        version = exact_version(tag[1:], 'latest GraphArch release')
        # Resolve the tag to a commit; target_commitish may merely say "main".
        revision = exact_commit(github_json(f'commits/{tag}').get('sha'), 'release tag commit')
        return cls(cls.RELEASE, version, revision)

    def outputs(self):
        return f'kind={self.kind}\nversion={self.version}\nrevision={self.revision}\n'


def main():
    chosen = EngineSelection.resolve(os.environ.get('GRAPHARCH_SOURCE_REVISION', ''),
                                     ActionCheckout.from_environment())
    with open(os.environ['GITHUB_OUTPUT'], 'a', encoding='utf-8') as output:
        output.write(chosen.outputs())


if __name__ == '__main__':
    try:
        main()
    except (OSError, KeyError, ValueError, tomllib.TOMLDecodeError,
            subprocess.CalledProcessError) as error:
        print(f'GraphArch selection: {error}', file=sys.stderr)
        sys.exit(1)
