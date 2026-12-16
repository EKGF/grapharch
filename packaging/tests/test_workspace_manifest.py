import sys
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / 'packaging'))

from workspace_manifest import SIBLING, bump_manifest, manifest_version, member_names


class WorkspaceManifestTest(unittest.TestCase):
    def test_every_member_crate_pin_is_a_recognised_sibling(self):
        # A crate name with a digit (grapharch-collectors-w3c) was once left
        # at the old version by a release, breaking every build of main.
        text = (ROOT / 'Cargo.toml').read_text(encoding='utf-8')
        pinned = {match.group(0).split(' = ', 1)[0] for match in SIBLING.finditer(text)}
        members = set(member_names(ROOT)) - {'grapharch'}
        self.assertEqual(pinned, members)

    def test_bump_moves_every_sibling_pin(self):
        text = (
            '[workspace.package]\nversion = "0.2.64"\n\n[workspace.dependencies]\n'
            'grapharch-core = { path = "crates/grapharch-core", version = "=0.2.64" }\n'
            'grapharch-collectors-w3c = { path = "crates/grapharch-collectors-w3c", version = "=0.2.64" }\n'
        )
        bumped = bump_manifest(text, '0.2.64', '0.2.65')
        self.assertNotIn('=0.2.64', bumped)
        self.assertEqual(bumped.count('"=0.2.65"'), 2)
        self.assertEqual(manifest_version(bumped), '0.2.65')

    def test_bump_leaves_a_dependency_at_the_same_version_alone(self):
        text = (
            '[workspace.package]\nversion = "0.3.0"\n\n[workspace.dependencies]\n'
            'grapharch-core = { path = "crates/grapharch-core", version = "=0.3.0" }\n'
            'triplify = { version = "0.3.0", default-features = false }\n'
        )
        bumped = bump_manifest(text, '0.3.0', '0.3.1')
        self.assertEqual(manifest_version(bumped), '0.3.1')
        self.assertIn('"=0.3.1"', bumped)
        self.assertIn('triplify = { version = "0.3.0", default-features = false }', bumped)


if __name__ == '__main__':
    unittest.main()
