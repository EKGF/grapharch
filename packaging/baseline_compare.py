"""Compare the output directories of two builds of the same sources."""
from collections import Counter, defaultdict
from dataclasses import asdict, dataclass, field
from difflib import SequenceMatcher
import hashlib
from pathlib import Path
import re
import shutil
import subprocess

import baseline_graph
import baseline_links
from baseline_normalise import Normaliser, without_derived

TEXT = {'.css', '.csv', '.html', '.js', '.json', '.jsonld', '.lock', '.map', '.md', '.n3', '.nt',
        '.owl', '.puml', '.rdf', '.rq', '.svg', '.toml', '.trig', '.ttl', '.txt', '.typ', '.xml',
        '.yaml', '.yml', ''}
TOKEN = re.compile(rb'<[^<>\n]*>|\n|[^<>\n]+|[<>]')
# Most tokens of a changed region that are matched one by one.
MATCHED = 3000
# Fewest equal tokens that end a change.
APART = 4
# Dots per inch at which the pages of two PDFs are drawn to compare them.
RESOLUTION = 60
SAMPLE = 240


@dataclass
class Comparison:
    """What differs between two outputs."""
    files: tuple = (0, 0)
    sizes: tuple = (0, 0)
    added: list = field(default_factory=list)
    removed: list = field(default_factory=list)
    changed: list = field(default_factory=list)
    # Files that differ only in identifiers computed from content.
    derived: list = field(default_factory=list)
    # PDFs that differ although their text does not, apart from GraphArch's
    # own name.
    layout: list = field(default_factory=list)
    # PDFs whose text could not be read.
    unread: list = field(default_factory=list)
    normalised: Counter = field(default_factory=Counter)
    graphs: dict = field(default_factory=dict)
    links: dict = field(default_factory=dict)

    def differs(self):
        links = {name for name, value in self.links.items()
                 if value and name != 'links_broken_on_both'}
        return bool(self.added or self.removed or self.changed or self.layout or self.unread or
                    links)

    def record(self):
        return {**asdict(self), 'normalised': dict(self.normalised)}


def files(root):
    """Every file below `root`, by its relative path."""
    if not root.is_dir():
        return {}
    return {path.relative_to(root).as_posix(): path
            for path in sorted(root.rglob('*')) if path.is_file() or path.is_symlink()}


def jobs(tree):
    """The job identifiers that an output's own records name."""
    found = set()
    for name, path in tree.items():
        if name.endswith(('manifest.yaml', '.request.yaml')):
            found.update(Normaliser.jobs_in(path.read_bytes()))
    return found


def first_change(before, after):
    """The first differing region of two texts and how much changed."""
    old, new = TOKEN.findall(before), TOKEN.findall(after)
    start = 0
    while start < min(len(old), len(new)) and old[start] == new[start]:
        start += 1
    end = 0
    while end < min(len(old), len(new)) - start and old[-1 - end] == new[-1 - end]:
        end += 1
    old, new = old[start:len(old) - end], new[start:len(new) - end]
    if len(old) + len(new) <= MATCHED:
        last = 0, 0
        for match in SequenceMatcher(None, old, new, False).get_matching_blocks():
            if match.size >= APART or not match.size:
                if (match.a, match.b) != (0, 0):
                    last = match.a, match.b
                    break
        old, new = old[:last[0]], new[:last[1]]

    def shown(tokens):
        text = b''.join(tokens[:60]).decode('utf-8', 'replace').strip()
        return text if len(text) <= SAMPLE else text[:SAMPLE] + '…'
    return shown(old), shown(new)


def pdf_text(path):
    if shutil.which('pdftotext') is None:
        return None
    result = subprocess.run(['pdftotext', '-layout', str(path), '-'], capture_output=True)
    return result.stdout if result.returncode == 0 else None


def pdf_pages(path):
    """A digest of the picture of every page, or None when it cannot be drawn."""
    if shutil.which('pdftoppm') is None:
        return None
    with subprocess.Popen(['pdftoppm', '-r', str(RESOLUTION), str(path)],
                          stdout=subprocess.PIPE, stderr=subprocess.DEVNULL) as process:
        pages = []
        # Each picture is "P6", its width and height, 255, and its pixels.
        while header := process.stdout.readline():
            width, height = map(int, process.stdout.readline().split())
            process.stdout.readline()
            pixels = process.stdout.read(3 * width * height)
            pages.append(hashlib.sha256(header + pixels).digest())
    return pages if process.returncode == 0 else None


class TreeComparison:
    """One comparison in progress."""

    def __init__(self, before, after, generators, scratch):
        self.trees = files(before), files(after)
        self.normalisers = [Normaliser(generator, jobs(tree), other)
                            for generator, tree, other in
                            zip(generators, self.trees, reversed(generators))]
        self.scratch = scratch
        self.pages = {}
        self.result = Comparison(
            files=tuple(map(len, self.trees)),
            sizes=tuple(sum(path.lstat().st_size for path in tree.values())
                        for tree in self.trees))

    def run(self):
        old, new = self.trees
        self.result.added = sorted(new.keys() - old.keys())
        self.result.removed = sorted(old.keys() - new.keys())
        for name in sorted(old.keys() & new.keys()):
            self.compare(name, old[name], new[name])
        self.result.links = baseline_links.compare(*(self.site(side) for side in (0, 1)))
        return self.result

    def compare(self, name, before, after):
        if before.is_symlink() or after.is_symlink():
            if before.is_symlink() != after.is_symlink() or \
                    before.readlink() != after.readlink():
                self.result.changed.append({'file': name, 'before': 'link', 'after': 'link'})
        elif baseline_graph.same(before, after):
            return
        elif before.suffix == '.nq':
            self.graph(name, before, after)
        elif before.suffix == '.pdf':
            self.pdf(name, before, after)
        elif before.suffix in TEXT:
            self.text(name, before.read_bytes(), after.read_bytes())
        else:
            self.result.changed.append({'file': name, 'before': '(binary)', 'after': '(binary)'})

    def text(self, name, before, after):
        (old, old_rules), (new, new_rules) = (
            normaliser.apply(content)
            for normaliser, content in zip(self.normalisers, (before, after)))
        self.result.normalised.update(old_rules | new_rules)
        if old == new:
            return
        old, new = without_derived(old), without_derived(new)
        if old == new:
            self.result.derived.append(name)
            return
        removed, added = first_change(old, new)
        self.result.changed.append({'file': name, 'before': removed, 'after': added})

    def graph(self, name, before, after):
        status, rules, predicates = baseline_graph.compare(
            before, after, self.normalisers, self.scratch)
        self.result.normalised.update(rules)
        if status == 'derived':
            self.result.derived.append(name)
        elif status == 'changed':
            self.result.graphs[name] = predicates
            self.result.changed.append({
                'file': name, 'before': '(statements, see below)',
                'after': '(statements, see below)'})

    def pdf(self, name, before, after):
        texts = pdf_text(before), pdf_text(after)
        if None in texts:
            self.result.unread.append(name)
            return
        seen = len(self.result.changed), len(self.result.derived)
        self.text(name, *texts)
        if seen == (len(self.result.changed), len(self.result.derived)) and \
                not self.same_pages(before, after, texts):
            self.result.layout.append(name)

    def same_pages(self, before, after, texts):
        """Whether every page looks the same, or prints a name of GraphArch
        that differs, which explains the difference between the files."""
        pictures = pdf_pages(before), pdf_pages(after)
        if None in pictures or len(pictures[0]) != len(pictures[1]):
            return False
        # pdftotext ends every page with a form feed.
        pages = list(zip(*(text.split(b'\f') for text in texts)))
        renamed = [number for number, (old, new) in enumerate(pages) if old != new]
        return bool(renamed) and all(
            old == new or number in renamed
            for number, (old, new) in enumerate(zip(*pictures)))

    def site(self, side):
        """The pages of one side; equal pages are parsed once."""
        pages = {}
        for name, path in self.trees[side].items():
            if path.suffix != '.html' or path.is_symlink():
                continue
            content, _ = self.normalisers[side].apply(path.read_bytes())
            digest = hashlib.sha256(content).digest()
            if digest not in self.pages:
                self.pages[digest] = baseline_links.Page(content.decode('utf-8', 'replace'))
            pages[name] = self.pages[digest]
        return baseline_links.Site(self.trees[side].keys(), pages)


def compare(before, after, generators, scratch):
    return TreeComparison(Path(before), Path(after), generators, Path(scratch)).run()


def grouped(changed):
    """Files with the same first change, the largest group first."""
    groups = defaultdict(list)
    for change in changed:
        groups[(change['before'], change['after'])].append(change['file'])
    return sorted(groups.items(), key=lambda group: (-len(group[1]), group[1]))


def issues(before, after):
    """Quality issues on one side only, by severity and kind."""
    def plain(counter):
        result = Counter()
        for (kind, message), count in counter.items():
            result[(kind, without_derived(message.encode()).decode())] += count
        return result
    old, new = plain(before), plain(after)
    result = {}
    for kind in sorted({kind for kind, _ in old | new}):
        removed = {message: count for (key, message), count in (old - new).items() if key == kind}
        added = {message: count for (key, message), count in (new - old).items() if key == kind}
        totals = [sum(count for (key, _), count in side.items() if key == kind)
                  for side in (old, new)]
        result[kind] = {'before': totals[0], 'after': totals[1],
                        'removed': dict(sorted(removed.items())),
                        'added': dict(sorted(added.items()))}
    return result
