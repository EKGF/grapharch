"""Build one repository with one GraphArch and measure the build.

Run as a program, it starts one command and records its exit code, duration
and peak memory. That happens in a small process of its own because the
kernel starts the peak of a child at the size of the process that started it.
"""
from collections import Counter
from dataclasses import asdict, dataclass, field
import json
import os
from pathlib import Path
import re
import shutil
import signal
import subprocess
import sys
import time

# The target of the log lines that `StageClock` writes.
STAGE_CLOCK = 'grapharch_core::stage_clock'
PHASE = re.compile(r'build phase phase="([^"]+)" elapsed_us=(\d+)')
ISSUE = re.compile(r'(info|warning|error): (?:([a-z0-9]+(?:-[a-z0-9]+)*): )?(.*)')


@dataclass
class Build:
    """What one side did."""
    exits: list = field(default_factory=list)
    seconds: float = 0.0
    peak_bytes: int = 0
    phases: dict = field(default_factory=dict)
    issues: Counter = field(default_factory=Counter)

    def add(self, measured, log):
        self.exits.append(measured['exit'])
        self.seconds += measured['seconds']
        self.peak_bytes = max(self.peak_bytes, measured['peak_bytes'])
        for line in log.splitlines():
            if phase := PHASE.search(line):
                name = phase[1]
                self.phases[name] = self.phases.get(name, 0) + int(phase[2]) / 1e6
            elif issue := ISSUE.fullmatch(line):
                severity, kind, message = issue.groups()
                self.issues[(f'{severity} {kind or "(no kind)"}', message)] += 1

    def record(self):
        return {**asdict(self),
                'issues': sorted([*key, count] for key, count in self.issues.items())}


def environment(extra, cache):
    """This process's environment without what makes a build differ: the CI
    run, GraphArch settings and the cache of the user."""
    kept = {name: value for name, value in os.environ.items()
            if name.startswith(('GITHUB_TOKEN', 'GRAPHARCH_TYPST_')) or
            not name.startswith(('GITHUB_', 'GRAPHARCH_', 'RUNNER_'))}
    kept.pop('CI', None)
    return {**kept, 'NO_COLOR': '1', 'GRAPHARCH_CACHE_DIR': str(cache),
            'RUST_LOG': f'error,{STAGE_CLOCK}=debug', **extra}


def build(repository, side, binary, root, timeout):
    """Build in the same directory on both sides, so that no path differs,
    then move the output to `<side>/output`."""
    repository.restore(root)
    output = root / 'output'
    result = root / side
    shutil.rmtree(output, ignore_errors=True)
    shutil.rmtree(result, ignore_errors=True)
    result.mkdir(parents=True)
    values = {'grapharch': binary, 'output': output, 'root': root, 'files': root / 'files'}
    variables = environment(repository.variables(values), root / 'cache')
    done = Build()
    for number, command in enumerate(repository.command_lines(side, values), 1):
        log = result / f'{number}.stderr'
        measured = measure(command, root / repository.directory, variables, log,
                           result / f'{number}.stdout', timeout)
        done.add(measured, log.read_text(encoding='utf-8', errors='replace'))
        if measured['exit'] != 0:
            break
    if output.exists():
        output.rename(result / 'output')
    return done


def measure(command, directory, variables, stderr, stdout, timeout):
    report = stderr.with_suffix('.json')
    with stderr.open('wb') as errors, stdout.open('wb') as output:
        process = subprocess.Popen(
            [sys.executable, '-I', str(Path(__file__).resolve()), str(report), *command],
            cwd=directory, env=variables, stdin=subprocess.DEVNULL, stdout=output,
            stderr=errors, start_new_session=True)
        try:
            process.wait(timeout)
        except BaseException as error:
            os.killpg(process.pid, signal.SIGKILL)
            process.wait()
            if isinstance(error, subprocess.TimeoutExpired):
                return {'exit': 'timeout', 'seconds': float(timeout), 'peak_bytes': 0}
            raise
    return json.loads(report.read_text(encoding='utf-8'))


def main(report, *command):
    start = time.monotonic()
    try:
        process = subprocess.Popen(command)
    except OSError as error:
        print(f'error: cannot start {command[0]}: {error}', file=sys.stderr)
        measured = {'exit': 127, 'seconds': 0.0, 'peak_bytes': 0}
    else:
        _, status, usage = os.wait4(process.pid, 0)
        # macOS counts in bytes, Linux in KiB.
        unit = 1 if sys.platform == 'darwin' else 1024
        measured = {'exit': os.waitstatus_to_exitcode(status),
                    'seconds': time.monotonic() - start,
                    'peak_bytes': usage.ru_maxrss * unit}
    Path(report).write_text(json.dumps(measured), encoding='utf-8')


if __name__ == '__main__':
    main(*sys.argv[1:])
