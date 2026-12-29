"""GraphArch's own documentation never downloads from www.omg.org, which
refuses non-browser clients (HTTP 403)."""
from pathlib import Path
import re
import unittest

ROOT = Path(__file__).resolve().parents[2]


class DocsSources(unittest.TestCase):
    def test_omg_commons_terms_come_from_the_convenience_copies(self):
        definitions = (ROOT / 'docs/grapharch.ttl').read_text(encoding='utf-8')
        self.assertIsNone(
            re.search(r'ga:source\s+"https?://www\.omg\.org/', definitions),
            'an OMG document is fetched from www.omg.org')
        for copy in ('20250801/PartiesAndSituations.rdf',
                     '20230801/RolesAndCompositions.rdf'):
            self.assertRegex(
                definitions,
                r'ga:source "https://github\.com/EKGF/omg-commons\.git" ;\s+'
                rf'ga:sourcePath "{re.escape(copy)}" ;\s+'
                r'ga:gitRef "[0-9a-f]{40}"')


if __name__ == '__main__':
    unittest.main()
