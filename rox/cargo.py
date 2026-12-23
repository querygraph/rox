"""Ask Cargo which crates a package uses, with the versions and features that its lock file fixes.

This writes nothing in the project, uses no network, and runs no build script.
"""

import json
import os
import pathlib
import subprocess

TARGET = 'x86_64-unknown-linux-gnu'  # what Rattle builds for


def uses_others(manifest, features):
    """Whether a package needs another crate, when it has these features."""
    tables = [manifest, *manifest.get('target', {}).values()]
    turned_on = {word.removeprefix('dep:').split('/')[0] for name in features for word in manifest.get('features', {}).get(name, [])} | set(features)
    return any(not isinstance(each, dict) or not each.get('optional') or name in turned_on
               for table in tables for name, each in table.get('dependencies', {}).items())


def packages(manifest):
    """The package of a Cargo.toml, and what it uses, each as a dict with its place, features and dependencies."""
    command = ['cargo', 'metadata', '--locked', '--offline', '--format-version=1', f'--filter-platform={TARGET}', f'--manifest-path={manifest}']
    try:
        done = subprocess.run(command, cwd=manifest.parent, env=os.environ | {'RUSTUP_AUTO_INSTALL': '0'}, capture_output=True, text=True, timeout=60)
    except (FileNotFoundError, subprocess.TimeoutExpired):
        raise ValueError(f'{manifest.parent.name} uses other crates, and Cargo isn\'t there to say which.') from None
    if done.returncode:
        raise ValueError(f'{manifest.parent.name} uses other crates, and Cargo can\'t say which without writing or downloading. Run `cargo fetch` first.\n{done.stderr.strip()}')
    data = json.loads(done.stdout)
    known, nodes = {p['id']: p for p in data['packages']}, {n['id']: n for n in data['resolve']['nodes']}
    top = next(p['id'] for p in data['packages'] if pathlib.Path(p['manifest_path']).resolve() == manifest.resolve())
    found, libraries = {}, {}

    def visit(id):
        if id in found:
            return found[id]
        package, wanted = known[id], nodes[id]
        kinds = {kind: target for target in package['targets'] for kind in target['kind']}
        name = f'{package["name"]} {package["version"]}'
        library = kinds.get('lib') or kinds.get('rlib')
        unread = ''
        if id != top:
            if 'proc-macro' in kinds:
                unread = 'it is a procedural macro, and Rattle has none'
            elif not library:
                unread = 'it has no library that Rox can read'
            elif (other := libraries.setdefault(library['name'], name)) != name:
                unread = f'{other} is used too, and Rox can take only one version of a crate'
        each = found[id] = {'name': name, 'library': library and library['name'], 'root': library and pathlib.Path(library['src_path']), 'edition': package['edition'],
                            'features': tuple(sorted(nodes[id]['features'])), 'folder': pathlib.Path(package['manifest_path']).parent,
                            'near': package['source'] is None, 'script': 'custom-build' in kinds, 'uses': {}, 'unread': unread}
        for used in wanted['deps']:
            if any(kind['kind'] is None for kind in used['dep_kinds']):
                child = visit(used['pkg'])
                if used['name'] != child['library'] and child['library'] and not child['unread']:
                    child['unread'] = f'{name} calls it `{used["name"]}`, and Rox can\'t rename a crate yet'
                each['uses'][used['name']] = child
        if id != top and not unread and any('procedural macro' in child['unread'] for child in each['uses'].values()):
            each['unread'] = 'it is built on procedural macros, and Rattle has none'
        return each

    return visit(top), pathlib.Path(data['workspace_root'])
