"""Every test file belongs to a test program, so that its tests run."""
from pathlib import Path
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).parents[1]))
import ci_test_groups

TESTS = Path(__file__).resolve().parents[2] / 'tests'


class TestGroups(unittest.TestCase):
    def problems(self, files):
        with tempfile.TemporaryDirectory() as directory:
            tests = Path(directory)
            for name, text in files.items():
                (tests / name).parent.mkdir(parents=True, exist_ok=True)
                (tests / name).write_text(text, encoding='utf-8')
            return ci_test_groups.problems(tests)

    def test_every_test_file_of_this_repository_is_in_a_program(self):
        found = ci_test_groups.problems(TESTS)
        self.assertEqual(found, [], '\n' + '\n'.join(found))

    def test_a_loose_file_is_told_where_to_go(self):
        found = self.problems({'website/main.rs': 'mod pages;\n', 'website/pages.rs': '', 'cranes.rs': ''})
        self.assertEqual(found, ['tests/cranes.rs: put this file in tests/<group>/ and add it to main.rs (groups: website)'])

    def test_a_file_that_its_program_does_not_declare_is_found(self):
        found = self.problems({'website/main.rs': 'mod pages;\n', 'website/pages.rs': '', 'website/cranes.rs': ''})
        self.assertEqual(found, ['tests/website/cranes.rs: its tests never run; add `mod cranes;` to tests/website/main.rs'])

    def test_helpers_and_parts_of_a_test_file_are_followed(self):
        self.assertEqual(self.problems({
            'website/main.rs': '#[path = "../support/harbour.rs"]\nmod harbour;\n\n#[cfg(unix)]\nmod pages;\n',
            'website/pages.rs': 'mod part;\n#[path = "pages/other.rs"]\nmod renamed;\n',
            'website/pages/part.rs': '', 'website/pages/other.rs': '',
            'support/harbour.rs': '', 'fixtures/project/src/lib.rs': ''}), [])

    def test_a_helper_that_nothing_uses_is_found(self):
        found = self.problems({'website/main.rs': '', 'support/harbour.rs': ''})
        self.assertEqual(len(found), 1)
        self.assertIn('no test program declares this file', found[0])


if __name__ == '__main__':
    unittest.main()
