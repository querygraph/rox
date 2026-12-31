import assert from 'node:assert/strict'
import fs from 'node:fs/promises'
import os from 'node:os'
import path from 'node:path'
import {test} from 'node:test'
import {actions, changed, command, contextKey, editRange, ids, lessons, steps, walkthroughs} from '../lessons.ts'
import type {Lesson} from '../lessons.ts'
import {bundled, check, hash, prepare, result, rustExample} from '../lesson-run.ts'
import {panel} from '../lesson-panel.ts'

const examples = path.resolve(import.meta.dirname, '../../../examples/lessons')
const both = ['antt-proved', 'antt-new']
const output = (value: unknown, status = 0) => ({out: JSON.stringify(value), err: '', status})
function response(l: Lesson, source: string, patch: object = {}, operation = 'prove', exit = 0) {
  const row = {
    name: l.claim, kind: l.kind, owner: l.owner, verdict: 'proved', checkers: l.id === 'rust' ? ['rattle'] : both,
    statement: l.question, given: [l.given], ...patch
  }
  return output({format: 'rox-claims-1', exit, run: {operation, exit}, sources: {[l.file]: hash(source)}, evidence: {claims: [row]}}, exit)
}

test('a stopped Box check explains the delay without completing any lesson step', () => {
  const why = [{cause: 'AnTT unavailable or refused a proof', message: 'docker exceeded 120 seconds'}]
  for (const lesson of [lessons.blood, lessons.cpp]) {
    for (const step of ['prove', 'witness', 'replay'] as const) {
      const answer = response(lesson, 'text', {verdict: 'unknown', checkers: [], why}, step === 'witness' ? 'check' : step, 2)
      assert.throws(() => result(lesson, step, 'text', answer), /The check was stopped after 120 seconds, so nothing is said about this claim\. Try again when the computer is less busy\./)
      assert.throws(() => result(lesson, step, 'other text', answer), /another claim or editor version/)
    }
    const incomplete = response(lesson, 'text', {verdict: 'proved', why}, 'prove', 2)
    assert.throws(() => result(lesson, 'prove', 'text', incomplete), /unavailable/)
  }
})

test('the lesson shows Rat’s reason when Lox cannot start the proof', () => {
  const message = "Rat reported lox ended with 2 · <stdin>:1:10: fatal error: 'array' file not found"
  const reason = response(lessons.cpp, 'text', {verdict: 'unknown', checkers: [], why: [{message}]}, 'prove', 2)
  for (const answer of [reason, {status: 2, out: '', err: message}, output({message}, 2)]) {
    assert.throws(() => result(lessons.cpp, 'prove', 'text', answer), {message})
  }
  const view = panel(lessons.cpp, {done: 1, error: message, next: 'Rust'})
  assert.ok(view.includes('No result'))
  assert.ok(view.includes("lox ended with 2 · &lt;stdin&gt;:1:10: fatal error: 'array' file not found"))
  assert.ok(view.includes('data-action="prove"'))
})

test('each step has a distinct operation and completion requires its success context', () => {
  const entries = walkthroughs()
  assert.equal(entries.length, 4)
  const declared = new Set()
  for (const [i, id] of ids.entries()) {
    const l = lessons[id]
    assert.equal(entries[i].steps.length, steps.length)
    for (const [j, step] of steps.entries()) {
      const part = entries[i].steps[j]
      assert.ok(part.description.endsWith('[' + actions(l)[step] + '](command:' + command(id, step) + ')'))
      assert.deepEqual(part.completionEvents, ['onContext:' + contextKey(id, step)])
      declared.add(part.id)
    }
  }
  assert.equal(declared.size, 24)
})

test('only one edit, no workspace files and no arbitrary Rust execution', async t => {
  const temp = await fs.mkdtemp(path.join(os.tmpdir(), 'rox lesson test '))
  t.after(() => fs.rm(temp, {recursive: true, force: true}))
  for (const id of ids) {
    const l = lessons[id]
    const s = await prepare(l, examples, temp)
    const text = changed(l, s.original)
    assert.notEqual(text, s.original)
    assert.equal(text.replace(l.edit[1], l.edit[0]), s.original)
    assert.throws(() => changed(l, s.original + s.original))
    assert.throws(() => changed(l, text))
    assert.ok(editRange(text, l.line))
    if (id === 'rust') assert.equal(hash(text), rustExample)
    const no = () => assert.fail('an unrelated edit must be refused before any command')
    await assert.rejects(check(s, bundled(temp), 'witness', text + '\n', new AbortController().signal, no), /exact example/)
    assert.equal(await fs.readFile(path.join(s.project, l.file), 'utf8'), s.original)
    assert.deepEqual(await fs.readdir(s.dir), ['project'])
  }
})

test('a direct Rust walkthrough stops before checking the edit with an old rustc', {skip: process.platform === 'win32'}, async t => {
  const temp = await fs.mkdtemp(path.join(os.tmpdir(), 'rox old compiler '))
  t.after(() => fs.rm(temp, {recursive: true, force: true}))
  const p = bundled(temp)
  await fs.mkdir(path.dirname(p.rox), {recursive: true})
  await fs.writeFile(path.join(temp, 'rustc'), '#!/bin/sh\ntest "$1" = --version || exit 1\necho "rustc 1.75.0 (Ubuntu)"\n', {mode: 0o755})
  const s = await prepare(lessons.rust, examples, temp)
  const saved = process.env.PATH
  try {
    process.env.PATH = temp
    const start = () => assert.fail('the proof should not start')
    await assert.rejects(check(s, p, 'witness', changed(s.lesson, s.original), new AbortController().signal, start), /Rust 1\.75 is too old/)
  } finally {
    if (saved === undefined) delete process.env.PATH
    else process.env.PATH = saved
  }
  assert.deepEqual(await fs.readdir(s.dir), ['project'])
})

test('require the requested operation, checker set, source, statement and owner', () => {
  for (const id of ids) {
    const l = lessons[id]
    const run = (patch: object = {}) => response(l, 'source', patch)
    assert.equal(result(l, 'prove', 'source', run()).verdict, 'proved')
    assert.throws(() => result(l, 'replay', 'source', run()))
    assert.throws(() => result(l, 'prove', 'edit', run()))
    assert.throws(() => result(l, 'prove', 'source', {...run(), status: 1}))
    for (const patch of [{name: 'unrelated'}, {statement: ' '}, {owner: 'other'}, {kind: ''}, {verdict: 'open'},
      {given: [1]}, {checkers: ['antt-new']}, {checkers: ['antt-new', 'antt-new']}]) {
      assert.throws(() => result(l, 'prove', 'source', run(patch)))
    }
  }
})

test('an open Rust proof is inconclusive until the exact failing execution is identified', () => {
  const l = lessons.rust
  const source = '    cents / guests\n'
  const open = response(l, source, {verdict: 'open', checkers: []}, 'check', 1)
  const execution = (call: string, line = 1, fresh = true) => output({
    format: 'rox-check-1', verification: {examples: true, fresh, cache_hits: 0}, sources: {'share.rs': hash(source)},
    functions: [{name: 'share', safe: 'yes', panics: 'may', file: 'share.rs',
      example: {file: 'share.rs', line, call, message: 'attempt to divide by zero'}}]
  }, 1)
  assert.throws(() => result(l, 'witness', source, open))
  assert.throws(() => result(l, 'witness', source, open, execution('share(1, 1)')))
  assert.throws(() => result(l, 'witness', source, open, execution('share(0, 0)', 2)))
  assert.throws(() => result(l, 'witness', source, open, execution('share(0, 0)', 1, false)))
  const example = result(l, 'witness', source, open, execution('share(0, 0)'))
  assert.equal(example.verdict, 'panic')
  assert.ok(example.checked.includes('execution'))
})

test('a failed Rust build shows the first compiler error or the reason from Rox', () => {
  const l = lessons.rust
  const source = '    cents / guests\n'
  const open = response(l, source, {verdict: 'open', checkers: []}, 'check', 1)
  const note = "Rox couldn't build this crate with rustc to look for examples."
  const failed = output({format: 'rox-check-1', functions: [], notes: [note]}, 1)
  assert.throws(() => result(l, 'witness', source, open, failed), /couldn't build this crate with rustc/)
  const err = 'warning: unused import\nerror: the latest edition supported by this Rust version is 2021\nerror: aborting\n'
  for (const out of [failed.out, '']) {
    assert.throws(() => result(l, 'witness', source, open, {...failed, out, err}), {
      message: 'error: the latest edition supported by this Rust version is 2021'
    })
  }
})

test('counterexample sources are separate and the C++ and Blood answers must not be transposed', () => {
  const {oxcaml, blood, cpp} = lessons
  const refute = (l: Lesson, witness: object) => result(l, 'witness', 'edit',
    response(l, 'edit', {verdict: 'refuted', witness, why: [{message: 'standard(5000, 499)'}]}, 'check', 1))
  const order = {inputs: {subtotal: '5000'}, checked_by: ['vox']}
  assert.throws(() => refute(oxcaml, {...order, checked_by: both}))
  assert.equal(refute(oxcaml, order).checked, 'Vox · model execution')
  const wrap = {inputs: {i: '0', size: '1'}, checked_by: both}
  assert.throws(() => refute(blood, {...wrap, checked_by: ['vox']}))
  assert.equal(refute(blood, wrap).verdict, 'refuted')
  const pack = {inputs: {a: '1', b: '0'}, checked_by: both}
  assert.throws(() => refute(cpp, pack))
  assert.throws(() => refute(cpp, {...pack, results: {specification: '4294967296', pair: '2147483648'}}))
  assert.equal(refute(cpp, {...pack, results: {specification: '2147483648', pair: '4294967296'}}).verdict, 'refuted')
})

test('panel escapes engine text and only offers actions for the current step', () => {
  const l = lessons.blood
  const answer = result(l, 'prove', 'file', response(l, 'file', {given: ['<img src="x">']}))
  const html = panel(l, {done: 2, next: 'C++', result: answer})
  assert.ok(html.includes('&lt;img'))
  assert.ok(!html.includes('<img'))
  assert.ok(html.includes('data-action="change"'))
  assert.ok(!html.includes('data-action="reserved"'))
  assert.ok(!html.includes('data-action="replay"'))
  const busy = panel(l, {done: 4, next: 'C++', busy: 'Checking'})
  assert.ok(busy.includes('data-action="cancel"') && !busy.includes('data-action="repair"'))
  const blocked = panel(l, {done: 4, next: 'C++', blocked: 'Your edit', result: answer})
  assert.ok(blocked.includes('data-action="source"') && !blocked.includes('class="card proved"'))
  assert.ok(panel(l, {done: 6, next: 'C++'}).includes('data-action="reserved"'))
})
