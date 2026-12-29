"""The definitions that examples/fibo/prepare.py writes must be buildable."""
import importlib.util
from pathlib import Path
import subprocess
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]
SPEC = importlib.util.spec_from_file_location('prepare', ROOT / 'examples/fibo/prepare.py')
prepare = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(prepare)

ONTOLOGY = '''<?xml version="1.0"?>
<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"
    xmlns:owl="http://www.w3.org/2002/07/owl#" xmlns:ex="https://example.org/ledger/">
  <owl:Ontology rdf:about="https://example.org/ledger/"/>
</rdf:RDF>
'''


class FiboExample(unittest.TestCase):
    def test_each_renderer_is_named_by_its_iri(self):
        terms = (ROOT / 'crates/grapharch-core/ontology/renderers.ttl').read_text()
        with tempfile.TemporaryDirectory() as directory:
            source = Path(directory)
            (source / 'ledger.rdf').write_text(ONTOLOGY)
            git = ['git', '-C', directory, '-c', 'user.name=t', '-c', 'user.email=t@example.org',
                   '-c', 'commit.gpgsign=false', '-c', 'core.hooksPath=/dev/null']
            subprocess.run([*git, 'init', '--quiet'], check=True)
            subprocess.run([*git, 'add', '.'], check=True)
            subprocess.run([*git, 'commit', '--quiet', '-m', 'ledger'], check=True)
            for option, renderer in prepare.RENDERERS.items():
                with self.subTest(option=option):
                    output = source / '.grapharch'
                    prepare.prepare(source, output, 'Ledger', 'https://example.org/', option)
                    written = (output / 'publication.ttl').read_text()
                    self.assertIn(f'ga:renderer ga:{renderer};', written)
                    self.assertIn(f'\nga:{renderer} a ', terms)


if __name__ == '__main__':
    unittest.main()
