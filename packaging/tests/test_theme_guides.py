"""Every shipped theme has a documented, runnable HTML/PDF specimen."""
import importlib.util
import re
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]


class ThemeGuidesTests(unittest.TestCase):
    def test_gallery_covers_the_theme_catalogue(self):
        spec = importlib.util.spec_from_file_location('theme_gallery', ROOT / 'examples/theme-guide/build.py')
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
        catalogue = (ROOT / 'docs/other/ontology/themes.ttl').read_text()
        names = set(re.findall(r'^ga:(\w+) a ga:Theme\s*;', catalogue, re.M))
        self.assertEqual(names, {theme for _, theme in module.THEMES})
        guide = (ROOT / 'docs/usage/theme-style-guide.md').read_text()
        gallery = (ROOT / 'docs/usage/theme-gallery.md').read_text()
        self.assertNotIn('../../theme-gallery/', gallery)
        for slug, theme in module.THEMES:
            self.assertIn(f'`ga:{theme}`', guide)
            self.assertIn(f'https://ekgf.github.io/grapharch/theme-gallery/{slug}/site/', gallery)
            self.assertIn(f'https://ekgf.github.io/grapharch/theme-gallery/{slug}/site/example-theme-guide.pdf', gallery)
        for section in ('Alignment', 'Hero', 'Footer', 'Accessibility', 'PDF', 'Verification'):
            self.assertIn(section, guide)


if __name__ == '__main__':
    unittest.main()
