"""rox check PATH"""

import argparse
import json
import pathlib
import signal
import sys
import time

from . import approvals, crate as crates, memory, rattle
from .check import check, outline


def label(verdict):
    if verdict.safe == 'no':
        return '✗', 'not proved safe'
    if verdict.safe == 'unknown':
        return '?', 'not confirmed'
    mark, words = _panics(verdict)
    return ('!', words.replace('safe', 'safe if those set aside are', 1)) if verdict.safe == 'yes, if' else (mark, words)


def _panics(verdict):
    if any(rule.proved == 'no' for rule in verdict.rules):
        return '✗', 'safe, but a rule isn\'t proved'
    if verdict.panics == 'may':
        return '!', f'safe, panics on `{verdict.example["call"]}`' if verdict.example else 'safe, may panic'
    if verdict.panics == 'unknown':
        return '?', 'safe, panics not confirmed'
    if verdict.panics != 'never':
        return '✓', 'safe, ' + next(r.text for r in verdict.rules if r.text.startswith('panics'))
    return '✓', 'safe, never panics' + {'yes': ', always ends', 'no': ', may not end'}.get(verdict.ends, '') + (' if its type parameters\' methods don\'t' if verdict.assumes_type_parameters else '')


def settled(verdict):
    """Whether everything that Rox asks of a function is proved."""
    return verdict.safe == 'yes' and verdict.panics in ('never', 'only when its rule says') and all(r.proved in ('yes', 'not asked') for r in verdict.rules) \
        and verdict.ends in ('yes', 'not asked')


def show(report, texts, shown, seconds):
    def place(file, reason):
        print(f'      line {reason.line}: {reason.message}')
        lines = texts.get(file, '').splitlines()
        if 0 < reason.line <= len(lines):
            print(f'        {lines[reason.line - 1].strip()}')

    width = max([len(v.name) for v in shown], default=0)
    for file in dict.fromkeys(v.file for v in shown):
        print(file)
        for verdict in shown:
            if verdict.file != file:
                continue
            mark, words = label(verdict)
            print(f'  {mark} {verdict.name:<{width}}  {words}')
            for rule in verdict.rules:
                if rule.proved == 'yes' and not rule.text.startswith('panics'):
                    print(f'      proved: {rule.text}')
            if verdict.example:
                print(f'      ran it: {verdict.example["message"]}' + (f' (line {verdict.example["line"]})' if verdict.example['line'] else ''))
            for reason in verdict.reasons:
                place(file, reason)
    if report.refused:
        print('Rox stopped here:')
        for item in report.refused:
            print(f'  {item.file}')
            place(item.file, item)
    for note in report.notes:
        print(note)
    for each in report.approvals:
        words = {'approved': 'is the one that was approved', 'changed': 'isn\'t the one that was approved', 'gone': 'was approved and is gone',
                 'not checked': 'wasn\'t compared, because its file isn\'t in this crate'}[each['standing']]
        print(f'The rule for `{each["function"]}` in {each["file"]} {words}.')
    count = len(shown)
    safe = sum(v.safe == 'yes' for v in shown)
    supposed = sum(v.safe == 'yes, if' for v in shown)
    never = sum(v.panics == 'never' for v in shown)
    rules = [r for v in shown for r in v.rules]
    print(f'{count} function{"s" * (count != 1)}: {safe} safe, ' + (f'{supposed} safe if those set aside are, ' if supposed else '') + f'{never} never panic{"s" * (never == 1)}'
          + (f', {sum(r.proved == "yes" for r in rules)} of {sum(r.proved != "not asked" for r in rules)} rules proved' if rules else '') + f'. {seconds:.0f} seconds.')
    print('This covers Rattle\'s build of the code, and not rustc\'s. Running out of stack or memory isn\'t covered.')


def telling(build):
    """A `build` that says which round it is on."""
    count = 0

    def told(crates):
        nonlocal count
        count += 1
        print(json.dumps({'round': count}), file=sys.stderr, flush=True)
        return build(crates)
    return told


def main():
    parser = argparse.ArgumentParser(prog='rox', description='Prove things about ordinary Rust, using Rattle and AnTT.')
    commands = parser.add_subparsers(dest='command', required=True)
    command = commands.add_parser('check', help='say which functions are safe, and which can panic',
                                  description='Exit status: 0 if every function is proved safe, never panics beyond its rule and keeps '
                                              'its rules, 1 if not, and 2 if the check couldn\'t run.')
    command.add_argument('path', type=pathlib.Path, help='an .rs file, or a folder with a src/lib.rs or src/main.rs')
    command.add_argument('--json', action='store_true', help='print a report for other tools')
    command.add_argument('--approved', type=pathlib.Path, metavar='FILE', help='also fail if a rule isn\'t the one that was approved, going by a file '
                                                                               'that the editor exported')
    command.add_argument('--examples', action='store_true', help='also run the functions that may panic, on small and extreme values, to find an '
                                                                 'input that shows it')
    command.add_argument('--fresh', action='store_true', help='prove everything again, even what Rox remembers')
    command.add_argument('--ends', action='store_true', help='also say which functions always end, which takes longer')
    command.add_argument('--progress', action='store_true', help='print a JSON line on standard error before each build')
    listing = commands.add_parser('functions', help='list the functions of a file, for an editor')
    listing.add_argument('path', type=pathlib.Path)
    for each in (command, listing):
        each.add_argument('--visible', action='store_true', help='read a JSON object from standard input, with the text of files by full path, '
                                                                 'and use it in place of what is saved')
    options = parser.parse_args()
    start = time.time()
    try:
        visible = json.load(sys.stdin) if options.visible else {}
        crate = crates.find(options.path, visible)
        if options.command == 'functions':
            print(json.dumps(outline(crate, options.path.resolve().relative_to(crate.folder).as_posix()), ensure_ascii=False))
            return 0
        rattle.start()
        signal.signal(signal.SIGTERM, lambda *_: sys.exit(143))
        build = rattle.build if options.fresh else memory.remembering()
        report = check(crate, telling(build) if options.progress else build, options.ends, options.examples)
        if options.approved:
            report.approvals = approvals.compare(options.approved, crate, report.functions)
    except (OSError, ValueError, rattle.Unavailable) as error:
        print(f'rox: {error}', file=sys.stderr)
        return 2
    path = options.path.resolve()
    only = path.relative_to(crate.folder).as_posix() if path.suffix == '.rs' else None
    shown = [v for v in report.functions if only in (None, v.file)]
    if options.json:
        print(json.dumps(report.data(), indent=2, ensure_ascii=False))
    else:
        show(report, crate.files, shown, time.time() - start)
    if report.refused:
        return 2
    held = all(each['standing'] in ('approved', 'not checked') for each in report.approvals)
    return 0 if held and all(map(settled, shown)) else 1
