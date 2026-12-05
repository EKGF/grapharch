"""Every shipped theme has a documented, runnable HTML/PDF specimen."""
import importlib.util
import re
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[2]


class ThemeGuidesTests(unittest.TestCase):
    def test_specimen_is_built_outside_the_engine_repository(self):
        spec = importlib.util.spec_from_file_location('theme_gallery', ROOT / 'examples/theme-guide/build.py')
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
        seen = []

        def engine(command, check):
            self.assertTrue(check)
            source = Path(command[command.index('--source') + 1]).resolve()
            self.assertNotIn(ROOT, source.parents,
                             'The specimen must not discover the engine checkout as its repository')
            expected = module.ROOT / 'content'
            self.assertEqual(sorted(path.name for path in source.iterdir()),
                             sorted(path.name for path in expected.iterdir()))
            for path in expected.iterdir():
                self.assertEqual((source / path.name).read_bytes(), path.read_bytes())
            seen.append(source)
            output = Path(command[command.index('--output-root') + 1])
            site = output / 'site'
            (site / 'guide').mkdir(parents=True)
            (site / 'index.html').write_text('<a href="example-theme-guide.pdf">PDF</a>')
            (site / 'guide/index.html').write_text('<h1>Reading page</h1>')
            (site / 'example-theme-guide.pdf').write_bytes(b'%PDF-1.7')
            (output / 'documentation.nq').write_text('retained specimen graph')

        with tempfile.TemporaryDirectory() as temporary:
            with patch.object(module.subprocess, 'run', side_effect=engine):
                module.build(Path(temporary) / 'gallery', ['grapharch'], 'repository')
        self.assertEqual(len(seen), 1)
        self.assertFalse(seen[0].exists(), 'Temporary specimen sources must be cleaned up')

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
