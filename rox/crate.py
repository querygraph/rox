"""Find the files that a crate is made of."""

from dataclasses import dataclass, field
import pathlib
import re
import tomllib

from .source import tokens


@dataclass
class Crate:
    folder: pathlib.Path  # the one that holds the root
    root: str
    files: dict = field(default_factory=dict)  # each file's path below the folder, and its text
    edition: str = '2024'
    features: tuple = ()


def find(path, visible=None):
    """The crate of a file, a folder or a Cargo.toml. `visible` has the text of files that an editor shows, by full path."""
    path, visible = path.resolve(), visible or {}
    if path.name == 'Cargo.toml':
        path = path.parent
    if path.is_dir():
        root = next((path / 'src' / name for name in ('lib.rs', 'main.rs') if (path / 'src' / name).exists()), None)
        if root is None:
            raise FileNotFoundError(f'{path} has no src/lib.rs or src/main.rs.')
        return _read(root, path, visible)
    package = next((p for p in path.parents if (p / 'Cargo.toml').exists()), None)
    if package and path.is_relative_to(package / 'src') and path.relative_to(package / 'src').parts[0] != 'bin':
        for name in ('lib.rs', 'main.rs'):
            root = package / 'src' / name
            if root.exists():
                crate = _read(root, package, visible)
                if path.relative_to(crate.folder).as_posix() in crate.files:
                    return crate
    return _read(path, package, visible)


def _read(root, package, visible):
    crate = Crate(root.parent, root.name)
    if package and (package / 'Cargo.toml').exists():
        manifest = tomllib.loads((package / 'Cargo.toml').read_text())
        edition = manifest.get('package', {}).get('edition', '2015')
        crate.edition = edition if isinstance(edition, str) else '2024'
        crate.features = _defaults(manifest.get('features', {}))

    def add(path, children):
        name = path.relative_to(crate.folder).as_posix()
        if name in crate.files:
            return
        text = visible[str(path)] if str(path) in visible else path.read_bytes().decode('utf-8')
        crate.files[name] = text
        for module in modules(text):
            for child in (children / f'{module}.rs', children / module / 'mod.rs'):
                if child.exists():
                    add(child, children / module)
                    break

    add(root, root.parent)
    return crate


def _defaults(features):
    chosen, waiting = [], ['default']
    while waiting:
        name = waiting.pop()
        if name in features and name not in chosen:
            chosen.append(name)
            waiting += features[name]
    return tuple(sorted(chosen))


def modules(text):
    """The names in `mod name;`. A module inside another's braces is left to Rattle to look for."""
    items = [t.text for t in tokens(text)]
    return [items[i + 1] for i in range(len(items) - 2) if items[i] == 'mod' and items[i + 2] == ';']


def marked_name(name, root):
    """Where a file goes in a marked copy. There, Rattle looks for `a.rt` and not for `a/mod.rt`."""
    if name == root:
        return 'lib.rt'
    return re.sub(r'(/mod)?\.rs$', '.rt', name)
