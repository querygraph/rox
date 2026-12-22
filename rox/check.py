"""Decide, for each function of a file, whether it is safe and whether it can panic.

Rattle checks a function against its callees' promises. So in a crate that promises never to panic, the
caller of a function that breaks the promise looks fine. We take the promise back from each function that
breaks it, and check again, until all that still promise it are proved in one build.
"""

from dataclasses import asdict, dataclass, field
import bisect
import hashlib

from . import explain, rattle
from .source import Copy, closure_marks, functions, without_tests

HEADER = '#![targets("x86_64-linux")] #![dialect(Rust)] #![never_panics]'
MAY_PANIC = 'panics_only_if { ⊤ }'


@dataclass
class Reason:
    line: int
    message: str
    goal: str


@dataclass
class Verdict:
    name: str
    line: int
    end_line: int
    safe: str = 'unknown'  # yes, no or unknown
    panics: str = 'unknown'  # never, may or unknown
    reasons: list = field(default_factory=list)
    # Rattle assumes that the methods of a type parameter don't panic.
    assumes_type_parameters: bool = False


@dataclass
class Report:
    file: str
    source: str  # the SHA-256 of what was checked
    functions: list
    refused: list  # places that Rattle can't read
    notes: list
    builds: int = 0

    def data(self):
        return {'format': 'rox-check-1'} | asdict(self)


class Lines:
    def __init__(self, text):
        self.starts = [0] + [i + 1 for i, c in enumerate(text) if c == '\n']

    def at(self, offset):
        return bisect.bisect_right(self.starts, offset)


def check(path, data, build=rattle.build):
    whole = data.decode('utf-8')
    text = without_tests(whole)
    lines, found = Lines(text), functions(text)
    verdicts = {f: Verdict(f.name, lines.at(f.start), lines.at(f.end - 1), assumes_type_parameters=f.generic) for f in found}
    report = Report(path, hashlib.sha256(data).hexdigest(), list(verdicts.values()), [], [])
    if text != whole:
        report.notes.append('Test code was left out.')

    key = 'c' + hashlib.sha256(path.encode()).hexdigest()[:12]
    plain, promise = key + '_safe', key + '_calm'
    # Rattle lets no `main` have a clause about panics, so the copy's has another name.
    marks = {'main': [(f.name_at, 'rox_') for f in found if f.name == 'main']}
    open_functions = set()

    def copy():
        return Copy(text, HEADER, [mark for group in marks.values() for mark in group])

    def owner(offset):
        """The innermost function around an offset."""
        around = [f for f in found if f.start <= offset < f.end]
        # Rattle points at an item's first word, such as `pub`.
        ahead = [f for f in found if lines.at(f.start) == lines.at(offset) and f.start >= offset]
        return max(around, key=lambda f: f.start) if around else ahead[0] if ahead else None

    def refuse(problem):
        reason = Reason(problem.line, problem.message, '')
        if reason not in report.refused:
            report.refused.append(reason)

    current = copy()
    results = build({plain: ('rs', text), promise: ('rt', current.text)})
    report.builds = 1
    safe, calm = results[plain], results[promise]

    if not safe.proved:
        for problem in safe.problems:
            if not problem.goals:
                refuse(problem)
                continue
            function = owner(lines.starts[problem.line - 1] + problem.column - 1)
            if function is None:
                refuse(problem)
                continue
            verdicts[function].safe = 'no'
            verdicts[function].reasons += [Reason(g.line, explain.safety(g), g.text) for g in problem.goals]
        report.notes.append('Rattle gives no verdict on a file with an open safety question, so the rest isn\'t confirmed.'
                            if not report.refused else 'Rattle can\'t read this file yet.')
        return report
    for verdict in verdicts.values():
        verdict.safe = 'yes'

    names = {}
    while not calm.proved:
        # Learn every open function's name first, so that a caller's message can cite it.
        opened, stuck = [], None
        for problem in calm.problems:
            offset = current.original(problem.line, problem.column)
            function = owner(offset)
            if not problem.goals or function is None or any(not g.name.endswith('-allowed') for g in problem.goals):
                stuck = Reason(max(problem.line - 1, 1), problem.message, '')
                break
            rattle_name = problem.message.split('`')[1] if '`' in problem.message else ''
            opened.append((problem, offset, function, rattle_name))
        if stuck is None:
            before = len(marks)
            for problem, offset, function, rattle_name in opened:
                closure = '-closure-' in rattle_name
                if not closure:
                    names[rattle_name] = names[rattle_name.split('-')[-1]] = function.name
                mark = closure_marks(text, offset, MAY_PANIC) if closure else [(function.body, MAY_PANIC + ' ')]
                if mark:
                    marks[offset if closure else function] = mark
                # Its closure may panic, so the function may too.
                marks.setdefault(function, [(function.body, MAY_PANIC + ' ')])
                open_functions.add(function)
                for goal in problem.goals:
                    reason = Reason(goal.line - 1, explain.panic(goal, names), goal.text)
                    if all((r.line, r.message) != (reason.line, reason.message) for r in verdicts[function].reasons):
                        verdicts[function].reasons.append(reason)
            if len(marks) == before:
                stuck = Reason(0, 'Rox can\'t mark a function that may panic.', '')
        if stuck:
            report.notes.append(f'Rox couldn\'t confirm which functions never panic: {stuck.message}'
                                + (f' (line {stuck.line})' if stuck.line else ''))
            break
        current = copy()
        calm = build({promise: ('rt', current.text)})[promise]
        report.builds += 1

    for function, verdict in verdicts.items():
        verdict.panics = 'may' if function in open_functions else 'never' if calm.proved else 'unknown'
        verdict.reasons.sort(key=lambda r: r.line)
    return report
