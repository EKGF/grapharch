"""Show what a GraphArch change does to the output of real repositories.

    baseline.py run --before GRAPHARCH --after GRAPHARCH --work DIRECTORY
    baseline.py compare BEFORE AFTER

Exits with 0 when nothing but computed identifiers differs, 1 when something
does, 2 when the comparison itself failed.
"""
import argparse
from dataclasses import dataclass
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import traceback

import baseline_compare
import baseline_report
import baseline_repositories
import baseline_run
from baseline_normalise import Generator

ROOT = Path(__file__).resolve().parents[1]


@dataclass
class Result:
    """Both builds of one repository and what differs."""
    name: str
    builds: tuple
    comparison: baseline_compare.Comparison
    issues: dict

    def differs(self):
        return (self.comparison.differs() or self.builds[0].exits != self.builds[1].exits or
                any(kind['added'] or kind['removed'] for kind in self.issues.values()))

    def verdict(self):
        if not any(self.comparison.files):
            return 'nothing was built on either side'
        text = ('different' if self.differs() else
                'only computed identifiers differ' if self.comparison.derived else
                'no difference')
        failed = [side for side, build in zip(baseline_repositories.SIDES, self.builds)
                  if build.exits[-1] != 0]
        return f'{text}, failed {" and ".join(failed)}' if failed else text

    def record(self):
        return {'name': self.name, 'verdict': self.verdict(),
                'builds': [build.record() for build in self.builds],
                'comparison': self.comparison.record(), 'issues': self.issues}


def outside_repository(path):
    """Results may describe private repositories, so they stay out of this one."""
    path = Path(path).expanduser().resolve()
    if path.is_relative_to(ROOT):
        raise ValueError(f'{path}: choose a place outside the GraphArch repository')
    return path


def version(binary):
    text = subprocess.run([str(binary), '--version'], capture_output=True, text=True,
                          check=True).stdout.strip()
    return text, Generator.read(text)


def run(arguments):
    work = outside_repository(arguments.work)
    report = outside_repository(arguments.report or work / 'report.md')
    repositories = baseline_repositories.load(
        arguments.repositories or [baseline_repositories.PUBLIC_SET])
    if arguments.only:
        unknown = set(arguments.only) - {repository.name for repository in repositories}
        if unknown:
            raise ValueError(f'unknown repository: {", ".join(sorted(unknown))}')
        repositories = [item for item in repositories if item.name in arguments.only]
    binaries = [Path(shutil.which(binary) or binary).resolve(strict=True)
                for binary in (arguments.before, arguments.after)]
    versions, generators = zip(*map(version, binaries))
    results = []
    for repository in repositories:
        root = work / repository.name
        root.mkdir(parents=True, exist_ok=True)
        builds = []
        for side, binary in zip(baseline_repositories.SIDES, binaries):
            print(f'{repository.name}: building {side}', file=sys.stderr, flush=True)
            builds.append(baseline_run.build(repository, side, binary, root, arguments.timeout))
        print(f'{repository.name}: comparing', file=sys.stderr, flush=True)
        comparison = baseline_compare.compare(
            *(root / side / 'output' for side in baseline_repositories.SIDES), generators,
            root / 'scratch')
        results.append(Result(repository.name, tuple(builds), comparison,
                              baseline_compare.issues(*(build.issues for build in builds))))
        # Written after every repository, so that an interrupted run is of use.
        write(report, versions, results)
    print('\n'.join(baseline_report.summary(results)))
    print(f'\nReport: {report}')
    if not all(any(result.comparison.files) for result in results):
        return 2
    return int(any(result.differs() for result in results))


def write(report, versions, results):
    report.parent.mkdir(parents=True, exist_ok=True)
    report.write_text(baseline_report.markdown(versions, results), encoding='utf-8')
    report.with_suffix('.json').write_text(json.dumps(
        {'versions': versions, 'results': [result.record() for result in results]},
        indent=1, ensure_ascii=False), encoding='utf-8')


def compare(arguments):
    for directory in (arguments.before, arguments.after):
        if not Path(directory).is_dir():
            raise ValueError(f'{directory}: no such directory')
    generators = [version(binary)[1] if binary else Generator()
                  for binary in (arguments.before_grapharch, arguments.after_grapharch)]
    with tempfile.TemporaryDirectory() as scratch:
        comparison = baseline_compare.compare(arguments.before, arguments.after, generators,
                                              scratch)
    lines = baseline_report.differences(comparison)
    print('\n'.join(lines).strip() or 'No difference.')
    return int(comparison.differs())


def main(arguments=None):
    parser = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(dest='command', required=True)
    command = commands.add_parser('run', help='build repositories with two GraphArch binaries')
    command.add_argument('--before', required=True, metavar='GRAPHARCH')
    command.add_argument('--after', required=True, metavar='GRAPHARCH')
    command.add_argument('--work', required=True, metavar='DIRECTORY',
                         help='checkouts, built outputs and logs; reused by the next run')
    command.add_argument('--repositories', action='append', metavar='FILE',
                         help='TOML file to use instead of the public set; repeatable')
    command.add_argument('--only', action='append', metavar='NAME', help='repeatable')
    command.add_argument('--report', metavar='FILE',
                         help='Markdown report, with a JSON file beside it '
                              '(default: report.md in the work directory)')
    command.add_argument('--timeout', type=float, default=3600, metavar='SECONDS',
                         help='for each command (default 3600)')
    command.set_defaults(action=run)
    command = commands.add_parser('compare', help='compare two built output directories')
    command.add_argument('before')
    command.add_argument('after')
    command.add_argument('--before-grapharch', metavar='GRAPHARCH',
                         help='the binary that built it, to normalise its version')
    command.add_argument('--after-grapharch', metavar='GRAPHARCH')
    command.set_defaults(action=compare)
    parsed = parser.parse_args(arguments)
    return parsed.action(parsed)


if __name__ == '__main__':
    try:
        sys.exit(main())
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        print(f'baseline: {error}', file=sys.stderr)
        sys.exit(2)
    except Exception:
        # Python's own exit code for an error is 1, which means "different".
        traceback.print_exc()
        sys.exit(2)
