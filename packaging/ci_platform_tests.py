"""Run the Windows and macOS test suite: unit tests plus the integration suites
whose behaviour depends on the platform (Git checkouts and line endings, paths,
the CLI, file watching, PDFs and images). Linux runs every integration suite."""
import subprocess
import sys

# The integration suites that exercise platform differences.
PLATFORM_TESTS = (
    'site_specs',
    'vendored_ontologies',
    'repository_sources',
    'repository_aware_build',
    'revision_build',
    'website_git_provenance',
    'source_links',
    'quick_build',
    'declared_targets',
    'publication_cli',
    'cli_command_layout',
    'serve',
    'build_identity',
    'build_location',
    'hosting_package',
    'root_relative_images',
    'collected_images',
    'site_file_homes',
    'book_workers',
    'pdf_structure',
    'companion_pdf',
    'rust_source_build',
    'python_repository_reference',
)


def command():
    suites = [argument for name in PLATFORM_TESTS for argument in ('--test', name)]
    # A test that fails on a slow runner is retried; nextest reports it flaky.
    return ['cargo', 'nextest', 'run', '--locked', '--all-features', '--no-fail-fast',
            '--retries', '2',
            '--lib', *suites]


def main():
    return subprocess.run(command(), check=False).returncode


if __name__ == '__main__':
    sys.exit(main())
