import assert from 'node:assert/strict'
import fs from 'node:fs/promises'
import os from 'node:os'
import path from 'node:path'
import test from 'node:test'
import {Approvals, changes, exported, standing} from '../approvals.ts'
import {manifest, settingsOf} from '../manifest.ts'
import {run} from '../process.ts'
import * as snapshots from '../snapshots.ts'
import * as text from '../text.ts'
import type {Approval, FunctionList, Verdict} from '../types.ts'
import {checked, each, headline, summary} from '../verdicts.ts'
import {read, waits} from './verdicts-1.ts'

test('the core names no language and no tool', async () => {
  const folder = path.join(import.meta.dirname, '..')
  const names = (await fs.readdir(folder)).filter(n => n.endsWith('.ts'))
  assert.ok(names.includes('editor.ts'))
  for (const name of names) {
    assert.doesNotMatch(await fs.readFile(path.join(folder, name), 'utf8'), /\b(rox|vox|rust\w*|rattle|o(x)?caml|antt|cargo)\b/i, name)
  }
})

test('byte positions become editor positions', () => {
  const source = '// é😀\nlet f = 1'
  const at = (s: string) => Buffer.byteLength(source.slice(0, source.indexOf(s)))
  // The shape that both tools' outlines have. An `id` is optional.
  const data: FunctionList = {proof: false, source: text.hash(source), functions: [{name: 'f', bytes: [at('let'), Buffer.byteLength(source)], nameBytes: [at('f ='), at('f =') + 1]}]}
  const [f] = text.functions(source, data)
  assert.deepEqual([f.id, source.slice(f.from, f.end), source.slice(f.nameStart, f.nameEnd)], ['f', 'let f = 1', 'f'])
  assert.throws(() => text.functions(source + ' ', data), /another version/)
  assert.throws(() => text.functions(source, {...data, functions: [{...data.functions[0], bytes: [4, 6]}]}), /invalid position/)
  assert.deepEqual(text.range('  é = x;\n', {line: 1}), [[0, 2], [0, 8]])
  assert.deepEqual(text.range('é = x', {span: [[1, 5], [1, 6]]}), [[0, 4], [0, 5]])
})

test('a selection finds the innermost function', () => {
  const items = [{id: 'a', from: 0, end: 90}, {id: 'b', from: 20, end: 40}, {id: 'c', from: 95, end: 99}]
  assert.equal(text.atSelection(items, 25, 25)?.id, 'b')
  assert.equal(text.atSelection(items, 50, 50)?.id, 'a')
  assert.equal(text.atSelection(items, 92, 97)?.id, 'c')
  assert.equal(text.atSelection(items, 30, 97), undefined)
})

test('a snapshot has what is on the screen', async t => {
  const folder = await fs.mkdtemp(path.join(os.tmpdir(), 'core-'))
  t.after(() => fs.rm(folder, {recursive: true}))
  await fs.writeFile(path.join(folder, 'a'), 'saved')
  await fs.writeFile(path.join(folder, 'b'), 'saved')
  const seen = (dirty: boolean) => (file: string) => path.basename(file) === 'a' ? {text: 'edited', dirty} : undefined
  const first = await snapshots.capture(folder, 'a', ['a', 'b'], seen(true), ['c'])
  assert.deepEqual([String(first.files.a), String(first.files.b), Object.keys(first.files), first.dirty], ['edited', 'saved', ['a', 'b'], true])
  await assert.rejects(snapshots.capture(folder, 'a', ['a'], seen(false)), /differs from the saved file/)
  await fs.writeFile(path.join(folder, 'c'), '')
  assert.equal(snapshots.same(first, await snapshots.capture(folder, 'a', ['a', 'b'], seen(true), ['c'])), false)
})

test('an approval outlives an edit, and reports a changed rule', () => {
  const kept = new Map<string, Approval | undefined>()
  const approvals = new Approvals({get: k => kept.get(k), update: (k, v) => kept.set(k, v)}, 'x')
  const before = {files: {a: Buffer.from('1')}}, after = {files: {b: Buffer.from('2')}}
  assert.equal(standing({digest: 'p'}, approvals.get('f', 'g')), 'new')
  approvals.approve('f', 'g', {digest: 'p'}, before)
  const saved = approvals.get('f', 'g')!
  assert.deepEqual([standing({digest: 'p'}, saved), standing({digest: 'q'}, saved), standing(undefined, saved), standing(undefined, undefined)],
    ['approved', 'changed', 'removed', 'none'])
  assert.deepEqual(changes(saved, after), [{file: 'a', before: '1', after: ''}, {file: 'b', before: '', after: '2'}])
})

test('a proof does not hide an approval that no longer holds', () => {
  const found = {verdict: 'proved', sentence: 'fine'} as const
  for (const where of ['none', 'new', 'approved'] as const) assert.deepEqual(headline(found, where), {icon: 'verified-filled', sentence: 'fine'})
  for (const where of ['changed', 'removed'] as const) {
    assert.equal(headline(found, where).icon, 'warning')
    assert.match(headline(found, where).sentence, /approved rule/)
  }
})

test('a rule that could not be read says nothing about its approval', () => {
  assert.deepEqual([standing(null, {digest: 'p'}), standing(null), standing(undefined, {digest: 'p'})], ['unknown', 'none', 'removed'])
  for (const verdict of ['proved', 'partial'] as const) assert.equal(headline({verdict, sentence: 'fine'}, 'unknown').sentence, 'approved rule not compared')
  for (const verdict of ['refuted', 'open', 'unknown'] as const) assert.equal(headline({verdict, sentence: 'as is'}, 'unknown').sentence, 'as is')
})

test('a function without a verdict counts, and a file with one is not proved', () => {
  const fine = {verdict: 'proved', sentence: 'fine'} as const
  const all = each([{id: 'a'}, {id: 'b'}, {id: 'toString'}], {a: fine, elsewhere: fine})
  assert.deepEqual(all.map(({id, has, found}) => [id, has, found.verdict]), [['a', true, 'proved'], ['b', false, 'unknown'], ['toString', false, 'unknown']])
  assert.deepEqual(summary(all.map(item => item.found)), {verdict: 'unknown', sentence: '1 of 3 proved'})
})

test('approvals keep the place and shape that Vox 0.7.2 gave them', () => {
  const kept = new Map([['t.rule:["/x/a.t","f"]', {function: 'A.f', digest: 'p', sources: {'a.t': 'old'}}]])
  const saved = new Approvals({get: k => kept.get(k), update: () => assert.fail()}, 't').get('/x/a.t', 'f')!
  assert.equal(standing({digest: 'p'}, saved), 'approved')
  assert.deepEqual(changes(saved, {files: {'a.t': Buffer.from('new')}}), [{file: 'a.t', before: 'old', after: 'new'}])
})

test('exported approvals are the same on every machine', () => {
  const p = {digest: 'p', contract: {rules: ['r']}, sources: {'a.t': 'text'}}
  const first = exported('t', undefined, 'src/a.t', {g: p, f: {digest: 'q'}, h: undefined})
  assert.deepEqual(JSON.parse(first), {format: 'approved-rules-1', tool: 't', rules: [
    {file: 'src/a.t', function: 'f', digest: 'q'}, {file: 'src/a.t', function: 'g', digest: 'p', contract: {rules: ['r']}}]})
  assert.equal(exported('t', undefined, 'src/a.t', {f: {digest: 'q'}, g: p}), first)
  // Another file's rules stay, a forgotten one goes, and one that this check didn't cover stays.
  const next = JSON.parse(exported('t', exported('t', first, 'b.t', {f: p}), 'src/a.t', {f: undefined}))
  assert.deepEqual(next.rules.map((r: any) => r.file + ' ' + r.function), ['b.t f', 'src/a.t g'])
  for (const file of ['/x/a.t', 'C:/a.t', '../a.t', 'a\\b.t']) assert.throws(() => exported('t', undefined, file, {}), /folder that holds/)
  assert.throws(() => exported('u', first, 'a.t', {}), /something else/)
})

test('an unknown verdict is refused', () => {
  const result = (verdict: string) => ({functions: {f: {verdict: verdict as Verdict, sentence: 's'}}})
  assert.ok(checked(result('open'), 'f'))
  assert.throws(() => checked(result('fine'), 'f'), /no clear verdict/)
  assert.throws(() => checked(result('open'), 'g'), /no verdict for g/)
})

test('a report of verdicts has a reason for each failure', async () => {
  const {cases} = JSON.parse(await fs.readFile(path.join(import.meta.dirname, 'cases/verdicts-1.json'), 'utf8'))
  for (const {why, format = 'verdicts-1', unit, functions, waits: expected, waitsFor = [], refused} of cases) {
    const text = JSON.stringify({format, tool: 't', unit, functions})
    if (refused) assert.throws(() => read(text), why)
    else assert.deepEqual([waits(read(text)), waits(read(text), 'waitsFor')], [expected, waitsFor], why)
  }
})

test('a tool runs without a shell, reports as it goes, and can be stopped', async () => {
  const tool = (code: string) => ({command: process.execPath, args: ['-e', code], env: process.env, cwd: os.tmpdir()})
  const lines: string[] = [], signal = new AbortController().signal
  const {out, status} = await run(tool('process.stdin.pipe(process.stdout); console.error("a\\nb"); process.exitCode = 3'), '$HOME', signal, l => lines.push(l))
  assert.deepEqual([out, status, lines], ['$HOME', 3, ['a', 'b']])
  const abort = new AbortController()
  const started = Date.now(), waiting = run(tool('setTimeout(() => {}, 60000)'), '', abort.signal)
  setTimeout(() => abort.abort(), 200)
  await assert.rejects(waiting, {name: 'AbortError'})
  assert.ok(Date.now() - started < 10000)
})

test('every command in a menu exists, and settings take the prefix', () => {
  const {contributes} = manifest({id: 't', name: 'T', extension: '.t', commands: [{command: 't.more', title: 'More'}],
    menus: {'view/title': [{command: 't.more'}], 'explorer/context': [{command: 't.more'}]}})
  assert.deepEqual([contributes.menus['view/title'].length, contributes.menus['explorer/context'].length], [3, 1])
  const known = contributes.commands.map(c => c.command)
  for (const entry of Object.values(contributes.menus).flat()) assert.ok(known.includes(entry.command), entry.command)
  assert.ok(known.includes('t.more'))
  assert.ok(Object.keys(contributes.configuration.properties).every(key => key.startsWith('t.')))
})

test('a tool reads only its own settings', () => {
  // One extension can hold several tools. Two of their names can be as long as each other, and one can begin another.
  const keys = ['one.executable', 'two.executable', 'on.executable', 'one.deep.er', 'onetime']
  assert.deepEqual(settingsOf('one', keys), [['one.executable', 'executable'], ['one.deep.er', 'deep.er']])
  assert.deepEqual(settingsOf('two', keys), [['two.executable', 'executable']])
  assert.deepEqual(settingsOf('on', keys), [['on.executable', 'executable']])
  const {contributes} = manifest({id: 't', name: 'T', extension: '.t', settings: {'t.ends': {type: 'boolean'}}})
  assert.deepEqual(settingsOf('t', Object.keys(contributes.configuration.properties)).map(([, name]) => name), ['executable', 'codeLens', 'ends'])
})
