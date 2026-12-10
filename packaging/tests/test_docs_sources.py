"""GraphArch's own documentation never downloads from www.omg.org, which
refuses non-browser clients (HTTP 403)."""
from pathlib import Path
import re
import unittest

ROOT = Path(__file__).resolve().parents[2]


class DocsSources(unittest.TestCase):
    def test_omg_commons_terms_come_from_the_pinned_copies(self):
        definitions = (ROOT / 'docs/grapharch.ttl').read_text(encoding='utf-8')
        self.assertIsNone(
            re.search(r'ga:source\s+"https?://www\.omg\.org/', definitions),
            'an OMG document is fetched from www.omg.org')
        for copy in ('20250801/PartiesAndSituations.rdf',
                     '20230801/RolesAndCompositions.rdf'):
            self.assertIn(f'ga:sourcePath "examples/omg-commons/sources/{copy}"',
                          definitions)
            self.assertTrue((ROOT / 'examples/omg-commons/sources' / copy).is_file(), copy)


if __name__ == '__main__':
    unittest.main()
