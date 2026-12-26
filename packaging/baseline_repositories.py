"""The repositories a baseline builds, and their checkouts at fixed commits."""
from dataclasses import dataclass, field
from pathlib import Path, PurePosixPath
import re
import shutil
import subprocess
import tomllib

PUBLIC_SET = Path(__file__).with_name('baseline_repositories.toml')
SIDES = ('before', 'after')
PLACEHOLDER = re.compile(r'\{(\w+)\}')


def relative(value, name):
    """A path that stays below the directory it is used in."""
    path = PurePosixPath(value)
    if path.is_absolute() or '..' in path.parts or not path.parts:
        raise ValueError(f'{name}: expected a relative path without "..", got {value!r}')
    return str(path)


def known_keys(table, known, name):
    unknown = sorted(set(table) - set(known))
    if unknown:
        raise ValueError(f'{name}: unknown {", ".join(unknown)}')


@dataclass(frozen=True)
class Checkout:
    """One Git repository at one exact commit."""
    path: str
    url: str
    revision: str
    branch: str = 'main'
    depth: int = 0

    @classmethod
    def read(cls, table, name):
        known_keys(table, cls.__dataclass_fields__, name)
        checkout = cls(**{**table, 'path': relative(table.get('path', 'source'), name)})
        if not re.fullmatch(r'[0-9a-f]{40}', checkout.revision):
            raise ValueError(f'{name}: revision must be a full commit, got {checkout.revision!r}')
        if checkout.url.startswith('-') or checkout.branch.startswith('-'):
            raise ValueError(f'{name}: invalid url or branch')
        return checkout

    def git(self, root, *arguments):
        subprocess.run(['git', '-C', str(root / self.path), *arguments], check=True)

    def restore(self, root):
        """Exactly the files of the commit, on its branch, and nothing else."""
        directory = root / self.path
        if not (directory / '.git').is_dir():
            directory.mkdir(parents=True)
            self.git(root, 'init', '--quiet')
            self.git(root, 'remote', 'add', 'origin', self.url)
        self.git(root, 'remote', 'set-url', 'origin', self.url)
        tracking = f'refs/remotes/origin/{self.branch}'
        if self.fetched(directory) != f'{self.revision} {self.depth}':
            depth = [f'--depth={self.depth}'] if self.depth else []
            self.git(root, 'fetch', '--quiet', '--no-tags', *depth, 'origin',
                     f'+{self.revision}:{tracking}')
            (directory / '.git/baseline').write_text(f'{self.revision} {self.depth}',
                                                     encoding='utf-8')
        self.git(root, 'checkout', '--quiet', '--force', '-B', self.branch, self.revision)
        self.git(root, 'clean', '--quiet', '-ffdx')

    @staticmethod
    def fetched(directory):
        record = directory / '.git/baseline'
        return record.read_text(encoding='utf-8') if record.is_file() else None


@dataclass(frozen=True)
class Repository:
    """What to check out, and the commands that build it on each side."""
    name: str
    checkouts: tuple
    commands: dict
    directory: str
    environment: dict = field(default_factory=dict)
    files: dict = field(default_factory=dict)

    @classmethod
    def read(cls, table):
        name = table.get('name', '')
        if not re.fullmatch(r'[A-Za-z0-9][A-Za-z0-9._-]*', name):
            raise ValueError(f'invalid repository name {name!r}')
        known_keys(table, ('name', 'checkout', 'directory', 'commands', 'commands_before',
                           'commands_after', 'environment', 'files'), name)
        checkouts = tuple(Checkout.read(item, name) for item in table.get('checkout', ()))
        if not checkouts:
            raise ValueError(f'{name}: no checkout')
        commands = {}
        for side in SIDES:
            commands[side] = table.get(f'commands_{side}', table.get('commands'))
            if not commands[side] or not all(
                    isinstance(command, list) and command for command in commands[side]):
                raise ValueError(f'{name}: no commands for the {side} side')
        return cls(name, checkouts, commands,
                   relative(table.get('directory', checkouts[0].path), name),
                   table.get('environment', {}),
                   {relative(path, name): text for path, text in table.get('files', {}).items()})

    def restore(self, root):
        """The state every build starts from, the same on both sides."""
        for checkout in self.checkouts:
            checkout.restore(root)
        shutil.rmtree(root / 'files', ignore_errors=True)
        for path, text in self.files.items():
            file = root / 'files' / path
            file.parent.mkdir(parents=True, exist_ok=True)
            file.write_text(text, encoding='utf-8')

    def command_lines(self, side, values):
        return [[expand(argument, values) for argument in command]
                for command in self.commands[side]]

    def variables(self, values):
        return {name: expand(value, values) for name, value in self.environment.items()}


def expand(text, values):
    """Fill in {grapharch}, {output}, {root} and {files}."""
    def value(match):
        if match[1] not in values:
            raise ValueError(f'unknown placeholder {match[0]} in {text!r}')
        return str(values[match[1]])
    return PLACEHOLDER.sub(value, text)


def load(files):
    repositories = []
    for file in files:
        document = tomllib.loads(Path(file).read_text(encoding='utf-8'))
        known_keys(document, ('repository',), str(file))
        repositories += [Repository.read(table) for table in document.get('repository', ())]
    names = [repository.name for repository in repositories]
    repeated = sorted({name for name in names if names.count(name) > 1})
    if repeated:
        raise ValueError(f'repository named twice: {", ".join(repeated)}')
    return repositories
