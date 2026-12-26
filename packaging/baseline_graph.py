"""Compare two N-Quads files that may be far larger than memory.

GraphArch keeps each collected contribution in a graph with a random name and
describes those graphs in `urn:grapharch:control`. A graph is renamed to what
that description says about it, the lines are sorted by the `sort` program,
and the two sorted files are read side by side.
"""
from collections import Counter
import hashlib
import os
import re
import subprocess

from baseline_normalise import without_derived

CONTROL = b' <urn:grapharch:control> .'
TERM = b'https://ekgf.org/ontology/grapharch#'
ATTEMPT = re.compile(rb'<urn:grapharch:attempt:([0-9a-f-]{36})> <' + TERM +
                     rb'(collector|project|source|stage|revision)> (.*)' + re.escape(CONTROL))
GRAPH = re.compile(rb'<urn:grapharch:graph:([0-9a-f]{64})> <' + TERM +
                   rb'(attempt|original)> (.*)' + re.escape(CONTROL))
RANDOM = re.compile(rb'urn:grapharch:(attempt|graph):([0-9a-f-]{36,64})(?=>)')
PREDICATE = re.compile(rb'(?:<[^>]*>|_:\S+) <([^>]*)>')
# When this build looked at something outside its sources.
OBSERVED = re.compile(
    rb'(<urn:grapharch:image-asset:[^>]*> <http://purl\.org/dc/terms/created>|'
    rb'<urn:grapharch:repository-profile-audit:[^>]*> '
    rb'<http://www\.w3\.org/ns/prov#generatedAtTime>) "[^"]*"')
# The copy of a published file is held in pieces; how many depends on its size.
PIECE = re.compile(rb'<urn:grapharch:published-artifact-chunk:|'
                   rb'<[^>]*> <' + TERM + rb'chunk> <urn:grapharch:published-artifact-chunk:')
SAMPLES = 3


def names(path):
    """The stable name of every attempt and graph: a hash of its description."""
    attempts, graphs = {}, {}
    with path.open('rb') as lines:
        for line in lines:
            if CONTROL not in line:
                continue
            line = line.rstrip(b'\n')
            if match := ATTEMPT.fullmatch(line):
                attempts.setdefault(match[1], []).append(match[2] + b' ' + match[3])
            elif match := GRAPH.fullmatch(line):
                graphs.setdefault(match[1], {})[match[2]] = match[3]

    def name(facts):
        return hashlib.sha256(b'\n'.join(sorted(facts))).hexdigest()[:16].encode()
    stable = {key: name(facts) for key, facts in attempts.items()}
    for key, facts in graphs.items():
        attempt = RANDOM.search(facts.get(b'attempt', b''))
        stable[key] = name([facts.get(b'original', b''),
                            stable.get(attempt[2], b'') if attempt else b''])
    return stable


def normalised(path, normaliser, target, derived):
    """Write the sorted, normalised lines to `target`; the rules used."""
    stable = {} if derived else names(path)
    used = set()

    def rename(match):
        if match[2] in stable:
            used.add('attempt')
        return b'urn:grapharch:' + match[1] + b':' + stable.get(match[2], match[2])
    unsorted = target.with_suffix('.unsorted')
    with path.open('rb') as lines, unsorted.open('wb') as output:
        for line in lines:
            if derived and PIECE.match(line):
                continue
            line, rules = normaliser.apply(line)
            used |= rules
            line, observed = OBSERVED.subn(rb'\1 "(time)"', line)
            if observed:
                used.add('observed')
            if derived:
                # Which contribution holds a statement is part of the
                # identifiers left out here.
                line = without_derived(RANDOM.sub(rb'urn:grapharch:\1:(random)', line))
            else:
                line = RANDOM.sub(rename, line)
            output.write(line)
    subprocess.run(['sort', '-o', str(target), str(unsorted)], check=True,
                   env={**os.environ, 'LC_ALL': 'C'})
    unsorted.unlink()
    return used


def same(before, after):
    with before.open('rb') as left, after.open('rb') as right:
        return (before.stat().st_size == after.stat().st_size and
                hashlib.file_digest(left, 'sha256').digest() ==
                hashlib.file_digest(right, 'sha256').digest())


def difference(before, after):
    """Statements on one side only, from two sorted files."""
    removed, added = Counter(), Counter()
    samples = {}

    def count(counter, line):
        predicate = PREDICATE.match(line)
        key = predicate[1].decode() if predicate else '(unreadable)'
        counter[key] += 1
        found = samples.setdefault(key, {'removed': [], 'added': []})[
            'removed' if counter is removed else 'added']
        if len(found) < SAMPLES:
            found.append(line.decode('utf-8', 'replace').rstrip()[:400])
    with before.open('rb') as left, after.open('rb') as right:
        old, new = left.readline(), right.readline()
        while old or new:
            if old == new:
                old, new = left.readline(), right.readline()
            elif not new or (old and old < new):
                count(removed, old)
                old = left.readline()
            else:
                count(added, new)
                new = right.readline()
    return {predicate: {'removed': removed[predicate], 'added': added[predicate],
                        'samples': samples[predicate]}
            for predicate in sorted(samples)}


def compare(before, after, normalisers, scratch):
    """`(status, rules used, statements by predicate)` of two graphs."""
    scratch.mkdir(parents=True, exist_ok=True)
    files = scratch / 'before.nq', scratch / 'after.nq'
    try:
        for derived, status in ((False, 'normalised'), (True, 'derived')):
            used = set()
            for path, normaliser, target in zip((before, after), normalisers, files):
                used |= normalised(path, normaliser, target, derived)
            if same(*files):
                return status, used | {'order'}, {}
        return 'changed', used | {'order'}, difference(*files)
    finally:
        for file in files:
            file.unlink(missing_ok=True)
