"""Read the release version and member crates of the Cargo workspace."""
from pathlib import Path
import re
import tomllib

# A workspace crate in `[workspace.dependencies]`, pinned to the exact
# workspace version: `grapharch-core = { path = "crates/grapharch-core", version = "=X.Y.Z" }`.
SIBLING = re.compile(r'(?m)^grapharch[a-z0-9-]* = \{ path = "[^"]+", version = "=([^"]+)" \}$')


def manifest_version(text):
    """The version a root manifest declares.

    The workspace manifest declares it once in `[workspace.package]`; the
    manifests of releases before the crate workspace declared it in
    `[package]`, which Action upgrades still read from older tags.
    """
    manifest = tomllib.loads(text)
    value = manifest.get('workspace', {}).get('package', {}).get('version')
    if value is None:
        value = manifest.get('package', {}).get('version')
    if not isinstance(value, str):
        raise ValueError('Cargo.toml declares no workspace or package version')
    return value


def bump_manifest(text, old, new):
    """The root manifest with the workspace version and every exact sibling
    pin moved from `old` to `new`."""
    # Anchored to a whole line: a dependency such as
    # `triplify = { version = "X.Y.Z" }` may share the workspace version.
    head = re.compile(rf'(?m)^version = "{re.escape(old)}"$')
    if len(head.findall(text)) != 1:
        raise ValueError('Cargo.toml must declare the workspace version exactly once')
    return SIBLING.sub(lambda m: m.group(0).replace(f'"={old}"', f'"={new}"'),
                       head.sub(f'version = "{new}"', text))


def member_names(root):
    """The package names of the root package and every `crates/*` member."""
    names = []
    for manifest in [Path(root) / 'Cargo.toml', *sorted((Path(root) / 'crates').glob('*/Cargo.toml'))]:
        package = tomllib.loads(manifest.read_text(encoding='utf-8')).get('package')
        if package is not None:
            names.append(package['name'])
    if 'grapharch' not in names:
        raise ValueError('the workspace root must be the grapharch package')
    return names


def bump_lockfile(text, names, old, new):
    """The lockfile with every workspace member moved from `old` to `new`."""
    for name in names:
        entry = f'name = "{name}"\nversion = "{old}"'
        if text.count(entry) != 1:
            raise ValueError(f'lockfile must identify workspace member {name} exactly once')
        text = text.replace(entry, f'name = "{name}"\nversion = "{new}"')
    return text


def pins_match(text, version):
    """Whether every exact workspace sibling pin names `version`."""
    pins = SIBLING.findall(text)
    return bool(pins) and all(pin == version for pin in pins)
