"""Hold a crate to the rules that a person approved and exported from the editor.

The file is the same on every machine: it names each source by its path from the file's own folder. A person
approves by putting a digest in it, and sees the change in review. This only compares, and never writes it.
"""

import json
import pathlib

FORMAT = 'approved-rules-1'


def compare(path, crate, functions):
    """How each approved rule stands: `approved`, `changed`, `gone`, or `not checked` if its file isn't in this crate."""
    path = path.resolve()
    data = json.loads(path.read_text(encoding='utf-8'))
    if not isinstance(data, dict) or data.get('format') != FORMAT or data.get('tool') != 'rox' or not isinstance(data.get('rules'), list):
        raise ValueError(f'{path.name} doesn\'t have rules approved for Rox.')
    now = {(v.file, v.id): v.promise for v in functions}
    found, seen = [], set()
    for rule in data['rules']:
        if not isinstance(rule, dict) or not all(isinstance(rule.get(key), str) for key in ('file', 'function', 'digest')):
            raise ValueError(f'{path.name} has a rule without a file, a function or a digest.')
        file, key = rule['file'], (rule['file'], rule['function'])
        if '\\' in file or pathlib.PurePosixPath(file).is_absolute() or '..' in pathlib.PurePosixPath(file).parts or key in seen:
            raise ValueError(f'{path.name} names {file} in a way that isn\'t portable, or twice.')
        seen.add(key)
        source = path.parent / file
        inside = source.is_relative_to(crate.folder) and source.relative_to(crate.folder).as_posix()
        if source.exists() and inside not in crate.files:
            standing = 'not checked'
        else:
            promise = now.get((inside, rule['function']))
            standing = 'gone' if promise is None else 'approved' if promise['digest'] == rule['digest'] else 'changed'
        found.append({'file': file, 'function': rule['function'], 'standing': standing})
    return found
