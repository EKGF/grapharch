import importlib.util
import json
import re
import struct
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).parents[1]))
import ci_candidate as candidate

REVISION = 'a' * 40
IDENTITY = {'revision': REVISION, 'run_id': '123', 'target': 'x86_64-unknown-linux-gnu', 'os': 'Linux', 'arch': 'x86_64', 'profile': 'test', 'features': 'all', 'generator_build': None}


class CandidateTests(unittest.TestCase):
    def test_consumer_retry_preserves_sealed_producer_build(self):
        from build_context import BuildContext
        environment = {'GITHUB_ACTIONS':'true', 'GITHUB_SHA':REVISION,
            'GITHUB_REPOSITORY':'EKGF/grapharch',
            'GITHUB_WORKFLOW_REF':'EKGF/grapharch/.github/workflows/pages.yml@refs/heads/main',
            'GITHUB_RUN_ID':'123', 'GITHUB_RUN_NUMBER':'7', 'GITHUB_RUN_ATTEMPT':'1'}
        with tempfile.TemporaryDirectory() as temporary, patch.dict(candidate.os.environ, environment, clear=True):
            producer = json.loads(BuildContext.current(REVISION).json())
            identity = dict(IDENTITY, generator_build=producer)
            root, engine, messages, manifest = self.fixture(temporary)
            with patch.object(candidate, 'identity', return_value=identity):
                candidate.record(root, REVISION, messages, manifest)
            with patch.dict(candidate.os.environ, {'GITHUB_RUN_ATTEMPT':'2'}), patch.object(candidate, 'identity', return_value=dict(IDENTITY)):
                self.assertEqual(candidate.verify(root, REVISION, manifest, 'engine'), engine)
                self.assertEqual(candidate.load(root, REVISION, manifest)['identity']['generator_build'], producer)
            with patch.dict(candidate.os.environ, {'GITHUB_RUN_ID':'999'}), patch.object(candidate, 'identity', return_value=dict(IDENTITY)):
                with self.assertRaisesRegex(ValueError, 'another build'):
                    candidate.verify(root, REVISION, manifest, 'engine')

    def test_rejects_generator_revision_from_another_checkout(self):
        with patch.dict(candidate.os.environ, {'GRAPHARCH_BUILD_REVISION':'b'*40}), patch.object(candidate,'validate_checkout'):
            with self.assertRaisesRegex(ValueError,'generator identity'):
                candidate.identity(Path.cwd(),REVISION)

    def fixture(self, directory):
        root = Path(directory).resolve()
        target = root / 'target/debug with spaces'
        target.mkdir(parents=True)
        engine = target / 'grapharch'
        engine.write_bytes(b'\x7fELF\x02\x01' + b'\0' * 12 + struct.pack('<H', 62) + b'candidate engine')
        harness = target / 'sparql'
        harness.write_bytes(b'\x7fELF\x02\x01' + b'\0' * 12 + struct.pack('<H', 62) + b'compiled test harness')
        messages = [{'reason': 'compiler-artifact', 'target': {'name': name, 'kind': [kind]},
                     'profile': {'test': test, 'opt_level': '0'}, 'features': [], 'executable': str(path)}
                    for name, kind, test, path in [('grapharch', 'bin', False, engine),
                        ('grapharch', 'bin', True, harness), ('sparql', 'test', True, harness)]]
        manifest = root / 'output/ci-engine.json'
        return root, engine, messages, manifest

    def test_reuses_exact_cli_with_space_safe_arguments(self):
        with tempfile.TemporaryDirectory() as temporary, patch.object(candidate, 'identity', return_value=IDENTITY):
            root, engine, messages, manifest = self.fixture(temporary)
            candidate.record(root, REVISION, messages, manifest)
            self.assertEqual(candidate.verify(root, REVISION, manifest, 'engine'), engine)
            with patch.object(candidate.subprocess, 'run') as run:
                candidate.execute(root, REVISION, manifest, 'engine', ['publication', 'a path', '$(literal)'])
                self.assertEqual(run.call_args.args[0], [str(engine), 'publication', 'a path', '$(literal)'])
                self.assertNotIn('shell', run.call_args.kwargs)

    def test_rejects_corruption_and_wrong_build_identity_without_rebuild(self):
        with tempfile.TemporaryDirectory() as temporary, patch.object(candidate, 'identity', return_value=IDENTITY):
            root, engine, messages, manifest = self.fixture(temporary)
            candidate.record(root, REVISION, messages, manifest)
            for key, value in [('revision', 'b' * 40), ('os', 'Windows'), ('arch', 'aarch64'),
                               ('profile', 'release'), ('features', 'default'), ('run_id', '456')]:
                with self.subTest(key=key), patch.object(candidate, 'identity', return_value=dict(IDENTITY, **{key: value})), self.assertRaisesRegex(ValueError, 'changed'):
                    candidate.verify(root, REVISION, manifest, 'engine')
            engine.write_bytes(b'corrupt')
            with self.assertRaisesRegex(ValueError, 'checksum'):
                candidate.verify(root, REVISION, manifest, 'engine')

    def test_rejects_manifest_tampering_missing_engine_and_escaped_target(self):
        with tempfile.TemporaryDirectory() as temporary, patch.object(candidate, 'identity', return_value=IDENTITY):
            root, engine, messages, manifest = self.fixture(temporary)
            with self.assertRaisesRegex(ValueError, 'did not produce the engine'):
                candidate.record(root, REVISION, messages[1:], manifest)
            with self.assertRaisesRegex(ValueError, 'duplicate'):
                candidate.record(root, REVISION, messages + messages[:1], manifest)
            candidate.record(root, REVISION, messages, manifest)
            body = json.loads(manifest.read_text()); body['identity']['features'] = 'default'
            manifest.write_text(json.dumps(body))
            with self.assertRaisesRegex(ValueError, 'fingerprint'):
                candidate.verify(root, REVISION, manifest, 'engine')
            outside = root / 'unexpected executable'; outside.write_bytes(b'exe')
            messages[0]['executable'] = str(outside)
            with self.assertRaisesRegex(ValueError, 'target directory'):
                candidate.record(root, REVISION, messages, manifest)

    def test_suites_do_not_repeat_full_self_documentation_checks(self):
        self.assertEqual(candidate.test_arguments('full'), [])
        self.assertEqual(candidate.test_arguments('sparql'), ['--test', 'sparql'])
        self.assertEqual(candidate.test_arguments('docs'), ['--test', 'documentation', '--test', 'platform', '--test', 'sparql'])
        self.assertEqual(candidate.test_arguments('docs', sparql=False), ['--test', 'documentation', '--test', 'platform'])

    def test_the_programs_and_tests_named_by_a_filter_exist(self):
        tests = Path(__file__).resolve().parents[2] / 'tests'
        with patch.object(candidate, 'verify'), patch.object(candidate.subprocess, 'run') as run:
            for group in ('docs', 'showcases', 'newest-showcases', 'sparql'):
                candidate.run_tests(Path('/w'), REVISION, Path('m.json'), group, True, 'f')
                command = run.call_args.args[0]
                expression = command[command.index('-E') + 1]
                programs = re.findall(r'binary\(=(\w+)\)', expression)
                modules = re.findall(r'test\((?:=|/\^)(\w+)::(\w*)', expression)
                self.assertTrue(programs)
                for program in programs:
                    self.assertTrue((tests / program / 'main.rs').is_file(), program)
                for module, function in modules:
                    source = tests / programs[-1] / f'{module}.rs'
                    self.assertIn(f'fn {function}', source.read_text(encoding='utf-8'))

    def test_a_test_partition_runs_one_hash_shard(self):
        with patch.object(candidate, 'verify'), patch.object(candidate.subprocess, 'run') as run:
            candidate.run_tests(Path('/w'), REVISION, Path('m.json'), 'remaining', True, 'f', partition='hash:2/3')
            command = run.call_args.args[0]
            self.assertEqual(command[command.index('--partition') + 1], 'hash:2/3')
            self.assertEqual(command[command.index('--retries') + 1], '2')
            candidate.run_tests(Path('/w'), REVISION, Path('m.json'), 'remaining', True, 'f')
            self.assertNotIn('--partition', run.call_args.args[0])
        with self.assertRaisesRegex(ValueError, 'partition'):
            candidate.run_tests(Path('/w'), REVISION, Path('m.json'), 'remaining', True, 'f', partition='count:1/3')

    def test_the_live_showcases_run_once_and_only_in_their_own_group(self):
        with patch.object(candidate, 'verify'), patch.object(candidate.subprocess, 'run') as run:
            expressions = set()
            for group in ('showcases', 'newest-showcases'):
                candidate.run_tests(Path('/w'), REVISION, Path('m.json'), group, False, 'f')
                command = run.call_args.args[0]
                expressions.add(command[command.index('-E') + 1])
                self.assertEqual(command[command.index('--run-ignored') + 1], 'only')
                self.assertEqual(command[command.index('--retries') + 1], '0')
            self.assertEqual(expressions, {
                'binary(=documentation) & test(=live_showcases::every_live_showcase_builds)',
                'binary(=documentation) & '
                'test(=live_showcases::every_followed_showcase_builds_at_its_newest_commit)'})
            candidate.run_tests(Path('/w'), REVISION, Path('m.json'), 'docs', True, 'f')
            self.assertNotIn('--run-ignored', run.call_args.args[0])
        self.assertIn('documentation', candidate.test_arguments('docs'))

    def test_rejects_wrong_executable_machine_even_with_an_authentic_hash(self):
        with tempfile.TemporaryDirectory() as temporary, patch.object(candidate, 'identity', return_value=IDENTITY):
            root, engine, messages, manifest = self.fixture(temporary)
            engine.write_bytes(b'\x7fELF\x02\x01' + b'\0' * 12 + struct.pack('<H', 183))
            with self.assertRaisesRegex(ValueError, 'machine'):
                candidate.record(root, REVISION, messages, manifest)

    def test_archive_corruption_and_other_producer_fingerprints_never_execute(self):
        with tempfile.TemporaryDirectory() as temporary, patch.object(candidate, 'identity', return_value=IDENTITY):
            root, _, messages, manifest = self.fixture(temporary)
            archive = root / 'candidate-tests.tar.zst'; archive.write_bytes(b'archive')
            body = candidate.record(root, REVISION, messages, manifest, archive)
            with patch.object(candidate.subprocess, 'run') as run:
                with self.assertRaisesRegex(ValueError, 'fingerprint'):
                    candidate.verify(root, REVISION, manifest, 'engine', 'b' * 64)
                archive.write_bytes(b'corrupt')
                # The archive resides beside its manifest in a real download.
                archive.replace(manifest.parent / archive.name)
                with self.assertRaisesRegex(ValueError, 'checksum'):
                    candidate.extract(root, REVISION, manifest, body['fingerprint'])
                run.assert_not_called()
