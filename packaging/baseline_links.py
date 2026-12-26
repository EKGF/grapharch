"""Which addresses a built site has, and which of its own links work."""
from html.parser import HTMLParser
import posixpath
from urllib.parse import unquote, urljoin, urlsplit

LOCAL = 'http://output.invalid/'
# Anchors of notes, which are computed from content.
COMPUTED = ('ga-note-',)
IGNORED = ('mailto:', 'tel:', 'javascript:', 'data:', 'urn:')


class Page(HTMLParser):
    """The anchors, links and canonical address of one page."""

    def __init__(self, text):
        super().__init__()
        self.anchors, self.links = set(), set()
        self.canonical = self.base = None
        self.feed(text)
        self.close()

    def handle_starttag(self, tag, attributes):
        values = dict(attributes)
        for name in ('id', 'name') if tag == 'a' else ('id',):
            if values.get(name):
                self.anchors.add(values[name])
        if tag == 'base':
            self.base = self.base or values.get('href')
        elif tag == 'link' and 'canonical' in (values.get('rel') or '').split():
            self.canonical = values.get('href')
        else:
            for name in ('href', 'src'):
                link = values.get(name)
                if link and not link.lower().startswith(IGNORED):
                    self.links.add(link)


def route(path):
    """The address of a file: a directory for its index page."""
    if path == 'index.html':
        return './'
    return path[:-len('index.html')] if path.endswith('/index.html') else path


class Site:
    """All files of one output, with the pages parsed."""

    def __init__(self, files, pages):
        self.files = files
        self.pages = pages
        self.deployed = {}
        for path, page in pages.items():
            if page.canonical and posixpath.basename(path) == 'index.html':
                self.deployed.setdefault(page.canonical.split('#')[0], posixpath.dirname(path))

    def resolve(self, path, link):
        """The file and anchor that a link leads to, or None when it leaves
        this output."""
        base = LOCAL + path
        if self.pages[path].base:
            base = urljoin(base, self.pages[path].base)
        try:
            parts = urlsplit(urljoin(base, link))
        except ValueError:
            return link, ''
        address = parts._replace(query='', fragment='').geturl()
        if address.startswith(LOCAL):
            target = unquote(address[len(LOCAL):])
        else:
            home = address
            while home not in self.deployed:
                home = home.rstrip('/').rpartition('/')[0] + '/'
                if home.count('/') < 3:
                    return None
            target = posixpath.join(self.deployed[home], unquote(address[len(home):]))
        return target, unquote(parts.fragment)

    def file(self, target):
        """What a static host serves for an address."""
        clean = posixpath.normpath(target) if target else '.'
        candidates = [clean] if target and not target.endswith('/') else []
        candidates += [posixpath.normpath(posixpath.join(clean, 'index.html'))]
        if target and not target.endswith('/'):
            candidates.append(clean + '.html')
        return next((path for path in candidates if path in self.files), None)

    def works(self, target, anchor):
        path = self.file(target)
        if path is None:
            return False
        # The browser handles an empty anchor, "top" and text fragments itself.
        if path not in self.pages or anchor in ('', 'top') or anchor.startswith(':~:'):
            return True
        return anchor in self.pages[path].anchors

    def broken(self):
        """`{(page, target): link}` of the links that lead nowhere here."""
        result = {}
        for path, page in self.pages.items():
            for link in page.links:
                resolved = self.resolve(path, link)
                if resolved and not self.works(*resolved):
                    result[(route(path), '#'.join(filter(None, resolved)))] = resolved
        return result


def compare(before, after):
    old, new = before.broken(), after.broken()
    stopped, introduced = [], []
    for key in sorted(new.keys() - old.keys()):
        (stopped if before.works(*new[key]) else introduced).append(key)
    routes = [{route(path) for path in site.pages} for site in (before, after)]
    anchors = {}
    for path in before.pages.keys() & after.pages.keys():
        lost = {anchor for anchor in before.pages[path].anchors - after.pages[path].anchors
                if not anchor.startswith(COMPUTED)}
        if lost:
            anchors[route(path)] = sorted(lost)
    return {'routes_added': sorted(routes[1] - routes[0]),
            'routes_removed': sorted(routes[0] - routes[1]),
            'links_stopped': stopped, 'links_introduced_broken': introduced,
            'links_repaired': sorted(old.keys() - new.keys()),
            'links_broken_on_both': len(old.keys() & new.keys()),
            'anchors_removed': dict(sorted(anchors.items()))}
