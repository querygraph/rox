"""Find the files that a crate is made of."""

from dataclasses import dataclass, field
import os
import pathlib
import re
import tomllib

from . import cargo
from .source import tokens


@dataclass
class Crate:
    folder: pathlib.Path  # the one that holds the root
    root: str
    files: dict = field(default_factory=dict)  # each file's path below the folder, and its text
    edition: str = '2024'
    features: tuple = ()
    name: str = ''  # with its version, if it is a dependency
    library: str = ''  # the name that code uses for it, if it is a dependency
    uses: dict = field(default_factory=dict)  # the other crates that it uses, by the name that it has for each
    beside: dict = field(default_factory=dict)  # other text in the project that decides what is checked, by its path from the folder
    unread: str = ''  # why Rox doesn't try to check it
    script: bool = False  # whether Cargo would run a build script for it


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

    def beside(path):
        text = path.read_text(encoding='utf-8')
        if visible.get(str(path), text) != text:
            raise ValueError(f'Save {path.name} first, since Cargo reads the saved one.')
        crate.beside[pathlib.Path(os.path.relpath(path, crate.folder)).as_posix()] = text
        return text

    if package and (package / 'Cargo.toml').exists():
        manifest = tomllib.loads(beside(package / 'Cargo.toml'))
        crate.script = manifest.get('package', {}).get('build', (package / 'build.rs').exists()) is not False
        edition = manifest.get('package', {}).get('edition', '2015')
        crate.edition = edition if isinstance(edition, str) else '2024'
        crate.features = _defaults(manifest.get('features', {}))
        if cargo.uses_others(manifest, crate.features):
            found, workspace = cargo.packages(package / 'Cargo.toml')
            crate.edition, crate.features = found['edition'], found['features']
            for name in ('Cargo.toml', 'Cargo.lock'):
                if (workspace / name).exists():
                    beside(workspace / name)
            made = {}
            crate.uses = {name: _used(each, visible, made) for name, each in found['uses'].items()}
            near = {each['name'] for each in _all(found) if each['near']}
            for other in made.values():
                if other.name in near:
                    for path, text in [*other.files.items(), *other.beside.items()]:
                        crate.beside[pathlib.Path(os.path.relpath(other.folder / path, crate.folder)).as_posix()] = text

    _add_files(crate, root, visible)
    return crate


def _used(found, visible, made):
    """The crate that Cargo found. One that several others use is made once."""
    if found['name'] not in made:
        manifest = found['folder'] / 'Cargo.toml'
        if not found['root']:  # such as a procedural macro, which has no items that we could name
            made[found['name']] = Crate(found['folder'], '', name=found['name'], unread=found['unread'])
            return made[found['name']]
        crate = Crate(found['root'].parent, found['root'].name, {}, found['edition'], found['features'], found['name'], script=found['script'], unread=found['unread'], library=found['library'])
        if found['near']:
            crate.beside[pathlib.Path(os.path.relpath(manifest, crate.folder)).as_posix()] = manifest.read_text(encoding='utf-8')
        _add_files(crate, found['root'], visible)
        made[found['name']] = crate
        crate.uses = {name: _used(each, visible, made) for name, each in found['uses'].items()}
    return made[found['name']]


def _all(found):
    seen, waiting = [], list(found['uses'].values())
    while waiting:
        each = waiting.pop()
        if each not in seen:
            seen.append(each)
            waiting += each['uses'].values()
    return seen


def _add_files(crate, root, visible):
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
