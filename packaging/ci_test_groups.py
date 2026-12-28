"""Every Rust file under tests/ belongs to one of a few test programs.

Cargo links every file directly in tests/ into a program of its own, with all
of GraphArch in it. A test file is therefore a module of tests/<group>/main.rs.
Cargo does not notice a file that no program declares: its tests never run.
"""
from pathlib import Path
import re
import sys

MODULE = re.compile(r'^[ \t]*(?:#\[path = "([^"]+)"\][ \t]*\n(?:[ \t]*#\[[^\n]*\][ \t]*\n)*)?[ \t]*(?:pub(?:\([^)]*\))? )?mod (\w+);', re.M)


def groups(tests):
    """The names of the test programs."""
    return sorted(program.parent.name for program in tests.glob('*/main.rs'))


def declared(file):
    """The files that `file` declares as its modules."""
    own = file.parent if file.name in ('main.rs', 'mod.rs') else file.parent / file.stem
    for path, name in MODULE.findall(file.read_text(encoding='utf-8')):
        candidates = [file.parent / path] if path else [own / f'{name}.rs', own / name / 'mod.rs']
        yield from (candidate.resolve() for candidate in candidates if candidate.is_file())


def problems(tests):
    """What is wrong with the files in tests/, with what to do about it."""
    tests = tests.resolve()
    reached, pending = set(), [program.resolve() for program in tests.glob('*/main.rs')]
    while pending:
        file = pending.pop()
        if file not in reached:
            reached.add(file)
            pending.extend(declared(file))
    found = []
    for file in sorted(tests.rglob('*.rs')):
        name = file.relative_to(tests)
        if name.parts[0] == 'fixtures' or file in reached:
            continue
        if len(name.parts) == 1:
            found.append(f'tests/{name}: put this file in tests/<group>/ and add it to main.rs '
                         f'(groups: {", ".join(groups(tests))})')
        elif (tests / name.parts[0] / 'main.rs').is_file() and len(name.parts) == 2:
            found.append(f'tests/{name}: its tests never run; add `mod {file.stem};` to tests/{name.parts[0]}/main.rs')
        else:
            found.append(f'tests/{name}: no test program declares this file; add it to the main.rs of a group, '
                         'or to the test file that uses it')
    return found


def main():
    found = problems(Path(__file__).resolve().parents[1] / 'tests')
    for problem in found:
        print(problem, file=sys.stderr)
    return 1 if found else 0


if __name__ == '__main__':
    sys.exit(main())
