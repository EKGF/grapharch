"""Run the Windows and macOS test suite: unit tests plus the integration tests
whose behaviour depends on the platform (Git checkouts and line endings, paths,
the CLI, file watching, PDFs and images), which are the files in
tests/platform/. Linux runs every integration test."""
import subprocess
import sys


def command():
    # A test that fails on a slow runner is retried; nextest reports it flaky.
    return ['cargo', 'nextest', 'run', '--locked', '--all-features', '--no-fail-fast',
            '--retries', '2',
            '--lib', '--test', 'platform']


def main():
    return subprocess.run(command(), check=False).returncode


if __name__ == '__main__':
    sys.exit(main())
