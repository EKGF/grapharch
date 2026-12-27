"""Take what differs between any two builds out of a comparison.

Every rule names what it replaces, so a report can say which rules were used
and in how many files. Nothing else is replaced: an identifier that a rule
does not know shows up as a difference.
"""
from dataclasses import dataclass
import re

RULES = {
    'job': 'the random identifiers of builds and sessions, and the names made from them',
    'temporary': 'the name of a temporary directory that a graph gives as the place of an output',
    'attempt': 'the random identifiers of collection attempts and of the named graphs that hold '
               'their data (graphs only)',
    'observed': 'the time at which a remote image was fetched or a repository profile was checked '
                '(graphs only)',
    'order': 'the order of the statements in an N-Quads file, which has no meaning',
    'generator': 'the version, build number, commit and workflow run of GraphArch itself',
}
DERIVED = ('identifiers computed from content (urn:grapharch:<kind>:<hash>, the names of publishing '
           'jobs and the anchors of notes), which all change '
           'when any source, version number or definition does, and the copies of published files '
           'that a graph holds, which are compared as files')

UUID = r'[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}'
JOB = re.compile(rb'^(?:job|session): (' + UUID.encode() + rb')$', re.M)
JOB_NAME = re.compile(rb'(urn:grapharch:(?:diagnostic-fragment|diagnostics|publication|quality|'
                      rb'quality-report|quality-result):)' + UUID.encode())
JOB_REVISION = re.compile(rb'(<urn:grapharch:diagnostics:)(' + UUID.encode() +
                          rb')(> <https://ekgf\.org/ontology/grapharch#revision> ")\2(?=")')
HASHED = re.compile(rb'(urn:grapharch:[a-z0-9:-]*?:|\bga-note-)[0-9a-f]{64}')
# In the text of a PDF an identifier may continue on the next line.
WRAPPED = re.compile(rb'(urn:grapharch:[a-z0-9:-]*?:)[0-9a-f]+\n\s+[0-9a-f]+\b')
# Since 0.3.50 the name of a publishing job is a hash of its sources, plan,
# target and options, and of the version of GraphArch.
JOB_HASH = re.compile(rb'^( *(?:(?:job|manifest): |"job": "))[0-9a-f]{64}(?=$|",?$)', re.M)
JOB_VALUE = re.compile(rb'(<urn:grapharch:(?:diagnostics|publication):)([0-9a-f]{64})'
                       rb'(> <(?:https://ekgf\.org/ontology/grapharch#revision|'
                       rb'http://purl\.org/dc/terms/identifier)> ")\2(?=")')
TEMPORARY = re.compile(rb'(#artifactDirectory> <file://[^>]*/)\.tmp[A-Za-z0-9]{6}(?=/)')
COPIED = re.compile(rb'(<urn:grapharch:published-artifact(?:-chunk)?:[^>]*> '
                    rb'<https://ekgf\.org/ontology/grapharch#'
                    rb'(?:base64|contentDigest|contentSize)>) "[^"]*"')
COPY = re.compile(rb'("published-artifact-v\d+:[^":]*:)[0-9a-f]{64}(?=")')
CREDIT = (
    re.compile(rb'(<a href="https://ekgf\.org/grapharch/") title="[^"]*">GraphArch [^<]*</a>'),
    re.compile(rb'<span class="generator-build"[^>]*></span>'),
)

# How each format tells what kind of build the generator is, once its version
# is replaced: HTML, the text of a PDF, Typst and a build record.
KIND = (
    (re.compile(rb'(\(generator\)(?:</a>)?) \((?:\(generator\)|release|build \d+|'
                rb'(?:local|source) (?:build|archive)[^()<]*)\)'), rb'\1 ((generator))'),
    (re.compile(rb'(\(generator\)"\)\]#text\(" \("\))'
                rb'(?:#link\("[^"]*"\)\[#text\("[^"]*"\)\]|#text\("[^"]*"\))'),
     rb'\1(generator)'),
    (re.compile(rb'"version": "[^"]*",(\s*"executable_sha256": )"[0-9a-f]{64}"'),
     rb'"version": "(generator)",\1"(generator)"'),
)


@dataclass(frozen=True)
class Generator:
    """How one GraphArch names itself, read from its `--version`."""
    version: str = ''
    build: str = ''
    revision: str = ''
    run: str = ''

    @classmethod
    def read(cls, text):
        first, _, details = text.partition('\n')
        version = re.match(r'grapharch (\S+)', first)
        if not version:
            raise ValueError(f'not the version of a GraphArch: {first!r}')
        build = re.search(r'\((build \d+)\)', first)
        revision = re.search(r'\b[0-9a-f]{40}\b', details)
        run = re.search(r'https://github\.com/\S+/actions/runs/\S+', details)
        return cls(version[1], *(found[found.lastindex or 0] if found else ''
                                 for found in (build, revision, run)))

    def replacements(self):
        """Longest first, so that no name is replaced inside another."""
        base = re.match(r'\d+\.\d+\.\d+', self.version)
        links = [f'<a href="{self.run}">{self.build}</a>' if self.run else '']
        names = [f'GraphArch {self.version}', f'GraphArch {base[0]}' if base else '',
                 self.run, self.revision, self.revision[:12]]
        return [(text.encode(), b'(generator)')
                for text in links + sorted(names, key=len, reverse=True) if text]


class Normaliser:
    """The rules for the output of one side.

    The names of the other side's GraphArch are replaced too: a commit that
    GraphArch was built from may also be the commit of the sources, and then
    it is in the output of both sides.
    """

    def __init__(self, generator, jobs=(), other=None):
        names = generator.replacements() + (other.replacements() if other else [])
        self.generator = sorted(dict(names).items(), key=lambda name: len(name[0]), reverse=True)
        self.jobs = [job for job in sorted(jobs)]

    @staticmethod
    def jobs_in(content):
        return JOB.findall(content)

    def apply(self, content):
        """The content without what always differs, and the rules used."""
        used = set()
        for job in self.jobs:
            if job in content:
                content = content.replace(job, b'(job)')
                used.add('job')
        content = JOB_REVISION.sub(rb'\1\2\3(job)', content)
        content, names = JOB_NAME.subn(rb'\1(job)', content)
        if names:
            used.add('job')
        content, names = TEMPORARY.subn(rb'\1(temporary)', content)
        if names:
            used.add('temporary')
        if not any(mark in content for mark in (b'generator-build', b'executable_sha256')) and \
                not any(name in content for name, _ in self.generator):
            return content, used
        original = content
        for credit in CREDIT:
            content = credit.sub(rb'(credit)', content)
        for name, placeholder in self.generator:
            content = content.replace(name, placeholder)
        for kind, placeholder in KIND:
            content = kind.sub(placeholder, content)
        if content != original:
            used.add('generator')
        return content, used


def without_derived(content):
    content = JOB_VALUE.sub(rb'\1\2\3(derived)', JOB_HASH.sub(rb'\1(derived)', content))
    content = COPY.sub(rb'\1(copy)', COPIED.sub(rb'\1 "(copy)"', content))
    content = HASHED.sub(rb'\1(derived)', content)
    return WRAPPED.sub(rb'\1(derived)', content)
