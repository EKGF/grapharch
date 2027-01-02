import importlib.util
from pathlib import Path
import unittest

spec = importlib.util.spec_from_file_location('ci_scope', Path(__file__).parents[1] / 'ci_scope.py')
scope = importlib.util.module_from_spec(spec)
spec.loader.exec_module(scope)


class ScopeTests(unittest.TestCase):
    def test_every_main_push_has_full_release_eligibility_checks(self):
        for paths in (['docs/usage/index.md'], ['README.md'], ['packaging/auto_release.py']):
            self.assertEqual(scope.select('candidate', 'push', 'refs/heads/main', paths),
                             {'docs': True, 'sparql': True, 'suite': 'full'})

    def test_embedded_ontology_and_mixed_edits_run_the_full_suite(self):
        for paths in (['crates/grapharch-core/ontology/publication.ttl'], ['docs/a.md', 'src/main.rs'], None):
            self.assertEqual(scope.select('candidate', 'push', 'refs/heads/main', paths)['suite'], 'full')

    def test_no_scope_asks_for_windows_or_macos(self):
        for mode, event in (('candidate', 'push'), ('candidate', 'pull_request'), ('docs', 'schedule')):
            self.assertNotIn('desktop', scope.select(mode, event, 'refs/heads/main', None))

    def test_feature_branch_does_not_implicitly_publish_docs(self):
        result = scope.select('candidate', 'push', 'refs/heads/feature/x', ['src/main.rs'])
        self.assertEqual(result['suite'], 'full')
        self.assertFalse(result['docs'])
        self.assertTrue(scope.select('candidate', 'pull_request', 'refs/pull/1/merge', ['src/main.rs'])['docs'])

    def test_manual_and_scheduled_workflows_have_explicit_linux_only_scope(self):
        self.assertEqual(scope.select('docs', 'schedule', 'refs/heads/main', None),
                         {'docs': True, 'sparql': False, 'suite': 'docs'})
        self.assertEqual(scope.select('sparql', 'workflow_dispatch', 'refs/heads/main', None),
                         {'docs': False, 'sparql': True, 'suite': 'sparql'})
        with self.assertRaises(ValueError):
            scope.select('latest', 'push', 'refs/heads/main', [])
