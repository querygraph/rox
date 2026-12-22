"""rox check FILE.rs"""

import argparse
import json
import pathlib
import sys
import time

from . import rattle
from .check import check


def label(verdict):
    if verdict.safe == 'no':
        return '✗', 'not proved safe'
    if verdict.safe == 'unknown':
        return '?', 'not confirmed'
    if verdict.panics == 'may':
        return '!', 'safe, may panic'
    if verdict.panics == 'unknown':
        return '?', 'safe, panics not confirmed'
    return '✓', 'safe, never panics' + (' if its type parameters\' methods don\'t' if verdict.assumes_type_parameters else '')


def show(report, text, seconds):
    source = text.splitlines()
    print(report.file)
    width = max([len(v.name) for v in report.functions], default=0)

    def reasons(items):
        for reason in items:
            print(f'      line {reason.line}: {reason.message}')
            if 0 < reason.line <= len(source):
                print(f'        {source[reason.line - 1].strip()}')

    for verdict in report.functions:
        mark, words = label(verdict)
        print(f'  {mark} {verdict.name:<{width}}  {words}')
        reasons(verdict.reasons)
    if report.refused:
        print('  Rattle stopped here:')
        reasons(report.refused)
    for note in report.notes:
        print(f'  {note}')
    count = len(report.functions)
    safe = sum(v.safe == 'yes' for v in report.functions)
    never = sum(v.panics == 'never' for v in report.functions)
    print(f'{count} function{"s" * (count != 1)}: {safe} safe, {never} never panic{"s" * (never == 1)}. {seconds:.0f} seconds.')
    print('This covers Rattle\'s build of the code, and not rustc\'s. Running out of stack or memory isn\'t covered.')


def main():
    parser = argparse.ArgumentParser(prog='rox', description='Prove things about ordinary Rust, using Rattle and AnTT.')
    commands = parser.add_subparsers(dest='command', required=True)
    command = commands.add_parser('check', help='say which functions are safe, and which can panic',
                                  description='Exit status: 0 if every function is proved safe and never panics, 1 if not, 2 if the check couldn\'t run.')
    command.add_argument('file', type=pathlib.Path)
    command.add_argument('--json', action='store_true', help='print a report for other tools')
    options = parser.parse_args()
    try:
        data = options.file.read_bytes()
        text = data.decode('utf-8')
        start = time.time()
        rattle.start()
        report = check(str(options.file.resolve()), data)
    except (OSError, UnicodeDecodeError, rattle.Unavailable) as error:
        print(f'rox: {error}', file=sys.stderr)
        return 2
    if options.json:
        print(json.dumps(report.data(), indent=2, ensure_ascii=False))
    else:
        show(report, text, time.time() - start)
    if report.refused:
        return 2
    return 0 if all(v.safe == 'yes' and v.panics == 'never' for v in report.functions) else 1
