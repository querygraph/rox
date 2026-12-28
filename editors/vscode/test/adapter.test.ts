import assert from 'node:assert/strict'
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import test from 'node:test'
import {adapter} from '../adapter.ts'
import {manifest} from '../core/manifest.ts'
import {hash} from '../core/text.ts'
import type {Options, Snapshot} from '../core/types.ts'
import {read as readVerdicts} from '../core/test/verdicts-1.ts'
import {checked} from '../core/verdicts.ts'
import type {FunctionVerdict, Report} from '../report.ts'

const source = 'fn f() {}'
const snapshot = {file: 'a.rs', files: {'a.rs': Buffer.from(source)}}
const verdict = (more: Partial<FunctionVerdict> = {}): FunctionVerdict => ({file: 'a.rs', name: 'f', id: 'f', line: 1, end_line: 1, safe: 'yes', panics: 'never', reasons: [], rules: [], ends: 'not asked', promise: null, ...more})
const report = (...functions: FunctionVerdict[]): Report => ({format: 'rox-check-1', sources: {'a.rs': hash(source)}, functions, refused: [], notes: []})
const read = (more: Partial<FunctionVerdict>) => checked(adapter.read(report(verdict(more)), snapshot), 'f').functions.f

test('refused rules cannot leave a green or approvable function', () => {
  const data = report(verdict({promise: {signature: source, digest: 'a'.repeat(64), types: {}, rules: ['ensures true']}}))
  data.refused.push({file: 'a.rs', line: 1, message: 'unsigned subtraction'})
  for (const item of [data, {...data, verdicts_error: 'incomplete'}]) {
    const result = adapter.read(item, snapshot)
    assert.equal(result.functions.f.verdict, 'unknown')
    assert.equal(adapter.rule(result, 'f'), undefined)
    assert.ok(result.problems.some(p => p.message === 'unsigned subtraction'))
  }
})

test('a fresh check bypasses saved answers and shows what the CLI actually ran', {skip: process.platform === 'win32'}, async () => {
  const cwd = fs.mkdtempSync(path.join(os.tmpdir(), 'Rox fresh '))
  const executable = path.join(cwd, 'rox')
  try {
    const result = report(verdict())
    result.target = 'x86_64-unknown-linux-gnu'
    result.verification = {fresh: true, cache_hits: 0, prover_batches: 2, rattle: 'revision', prover_sha256: 'archive',
      ends: false, examples: false, build_scripts: false, selected_file: 'a.rs'}
    const ask = (fresh: boolean, status = 0) => {
      fs.writeFileSync(executable, '#!/bin/sh\ncat >/dev/null\nprintf "%s\\n" "$@" >args\ncat reply\nexit ' + status + '\n', {mode: 0o700})
      fs.writeFileSync(path.join(cwd, 'reply'), JSON.stringify(result))
      return adapter.check({id: 'f', snapshot: {...snapshot, directory: cwd, watched: new Set(), dirty: true},
        options: {cwd, extension: cwd, storage: cwd, executable, fresh}, signal: new AbortController().signal, progress: () => {}})
    }
    const args = () => fs.readFileSync(path.join(cwd, 'args'), 'utf8').split('\n')
    const rows = adapter.read(await ask(true), snapshot).rows
    assert.ok(args().includes('--fresh'))
    assert.equal(rows.find(r => r.label === 'This check')?.detail, 'Saved answers bypassed')
    result.verification.cache_hits = 1
    assert.throws(() => adapter.read(result, snapshot), /inconsistent/)
    await assert.rejects(ask(true), /bypassed/)
    result.verification.fresh = false
    await ask(false, 1)
    assert.ok(!args().includes('--fresh'))
    await assert.rejects(ask(false, 2), /stopped/)
    delete result.verification
    await assert.rejects(ask(true), /bypassed/)
  } finally { fs.rmSync(cwd, {recursive: true, force: true}) }
})

test('each answer has its verdict and words', () => {
  const rule = {line: 1, text: 'panics only when a == 0', proved: 'yes'} as const
  const cases: [Partial<FunctionVerdict>, string, string][] = [
    [{}, 'proved', 'safe, never panics'],
    [{panics: 'only when its rule says', rules: [rule]}, 'proved', 'safe, panics only when a == 0'],
    [{ends: 'yes'}, 'proved', 'safe, never panics, always ends'],
    [{ends: 'no'}, 'partial', 'safe, never panics, may not end'],
    // Asked and not answered isn't proved.
    [{ends: 'unknown'}, 'partial', 'safe, never panics, ends not confirmed'],
    [{panics: 'only when its rule says', rules: [rule], ends: 'no'}, 'partial', 'safe, panics only when a == 0, may not end'],
    [{panics: 'only when its rule says', rules: [rule], ends: 'yes'}, 'proved', 'safe, panics only when a == 0, always ends'],
    [{rules: [{...rule, text: 'decreases n', proved: 'not asked'}]}, 'proved', 'safe, never panics'],
    [{panics: 'may'}, 'partial', 'safe, may panic'],
    [{panics: 'unknown'}, 'unknown', 'safe, panics not confirmed'],
    [{rules: [{...rule, proved: 'no'}]}, 'open', 'safe, but a rule isn\'t proved'],
    [{rules: [{...rule, proved: 'no', tested: {held: 100, broken: null}}]}, 'open', 'safe, but a rule isn\'t proved'],
    // A call that breaks a rule is an input that anybody can try.
    [{rules: [{...rule, text: 'ensures result > a', proved: 'no', tested: {held: null, broken: 'f(3)'}}]}, 'refuted', 'safe, but a rule is wrong after `f(3)`'],
    [{safe: 'yes, if', rules: [{...rule, proved: 'no', tested: {held: null, broken: 'f(3)'}}]}, 'refuted', 'safe if those set aside are, but a rule is wrong after `f(3)`'],
    [{rules: [{...rule, proved: 'unknown'}]}, 'unknown', 'safe, but a rule isn\'t confirmed'],
    [{safe: 'no', panics: 'unknown'}, 'open', 'not proved safe'],
    [{safe: 'yes, if'}, 'partial', 'safe if those set aside are, never panics'],
    [{safe: 'yes, if', panics: 'may'}, 'partial', 'safe if those set aside are, may panic'],
    [{rules: [{...rule, text: 'requires a > 0', proved: 'callers'}]}, 'proved', 'safe for callers that meet its `requires`, never panics'],
    [{safe: 'no', rules: [{...rule, text: 'requires a > 0', proved: 'callers'}]}, 'open', 'not proved safe'],
    [{safe: 'unknown', panics: 'unknown'}, 'unknown', 'not confirmed'],
    // Nothing is proved about a function that isn't known to be safe, whatever else the report says.
    [{safe: 'unknown', panics: 'never'}, 'unknown', 'not confirmed']]
  for (const [more, expected, sentence] of cases) {
    const found = read(more)
    assert.deepEqual([found.verdict, found.sentence], [expected, sentence])
  }
  assert.throws(() => read({panics: 'sometimes' as 'may'}), /doesn't know/)
})

// As in grotto-verdicts, an answer to one question needn't mean anything for another.
test('an unfamiliar answer from Rox cannot count as a proof', () => {
  const future = (fields: object) => read(fields as Partial<FunctionVerdict>)
  for (const word of ['maybe', 'never', 'constructor', null, ['yes']]) {
    const end = future({ends: word})
    assert.deepEqual([end.verdict, end.sentence], ['partial', 'safe, never panics, ends not confirmed'])
    const rule = future({rules: [{line: 1, text: 'ensures result > a', proved: word}]})
    assert.deepEqual([rule.verdict, rule.sentence, rule.rows?.[0].detail], ['unknown', "safe, but a rule isn't confirmed", 'Not confirmed'])
  }
  // A concrete counterexample still takes precedence.
  assert.equal(future({rules: [{line: 1, text: 'ensures false', proved: 'maybe', tested: {broken: 'f()'}}]}).verdict, 'refuted')
})

test('a claim about panics needs a panic rule that Rox was asked to prove', () => {
  const panic = {line: 1, text: 'panics only when a == 0', proved: 'yes'} as const
  const ruled = (rules: FunctionVerdict['rules']) => read({panics: 'only when its rule says', rules})
  assert.equal(ruled([]).verdict, 'unknown')
  assert.equal(ruled([{...panic, text: 'ensures true'}]).verdict, 'unknown')
  for (const proved of ['callers', 'not asked', 'unknown'] as const) {
    assert.equal(ruled([{...panic, proved}]).verdict, 'unknown')
  }
  assert.equal(ruled([{...panic, proved: 'no'}]).verdict, 'open')
  assert.equal(ruled([panic]).verdict, 'proved')
})

test('the editor and `rox verdicts` say the same of each function', () => {
  const kept = JSON.parse(fs.readFileSync(path.join(import.meta.dirname, '../../../rox/tests/verdicts.json'), 'utf8'))
  const files = Object.fromEntries(Object.entries(kept.files as Record<string, string>).map(([name, text]) => [name, Buffer.from(text)]))
  const shown = Object.entries(adapter.read(kept.report, {file: 'a.rs', files}).functions).map(([id, found]) => [id, found.verdict, found.sentence])
  const written = readVerdicts(JSON.stringify(kept.verdicts)).map(found => [found.function, found.verdict, kept.sentences[found.function]])
  assert.ok(shown.length > 20)
  assert.deepEqual(shown, written, 'in rox, run `ROX_KEEP=1 cargo test verdicts`')
})

test('a report about other files is refused', () => {
  assert.throws(() => adapter.read(report(verdict()), {file: 'a.rs', files: {'a.rs': Buffer.from('fn g() {}')}}), /other files/)
  assert.throws(() => adapter.read(report(verdict()), {file: 'a.rs', files: {...snapshot.files, 'b.rs': Buffer.from('')}}), /other files/)
  assert.throws(() => adapter.read({...report(verdict()), format: 'rox-check-2' as 'rox-check-1'}, snapshot), /another version/)
})

test('a rule comes with what has to be read', () => {
  const promise = {digest: 'd', signature: 'fn f ( p : P )', rules: ['ensures result == p.x'], types: {P: {x: 'u32'}}}
  const result = adapter.read(report(verdict({promise})), snapshot)
  assert.deepEqual(adapter.rule(result, 'f')!.rows.map(r => r.label), ['fn f ( p : P )', 'ensures result == p.x', 'P'])
  assert.equal(adapter.rule(adapter.read(report(verdict()), snapshot), 'f'), undefined)
})

test('package.json is up to date', () => {
  const at = (name: string) => JSON.parse(fs.readFileSync(path.join(import.meta.dirname, '..', name), 'utf8'))
  assert.deepEqual(at('package.json'), manifest(at('manifest.json')), 'run node build.ts --manifest')
})

test('a rule that isn\'t proved says what testing it gave', () => {
  const rule = {line: 1, text: 'ensures result <= 9', proved: 'no'} as const
  const detail = (tested?: {held: number | null, broken: string | null}) => read({rules: [{...rule, tested}]})?.rows?.[0]?.detail
  assert.equal(detail(), 'Not proved')
  assert.equal(detail({held: 40, broken: null}), 'Tested on 40 random calls, not proved')
  assert.equal(detail({held: null, broken: 'f(1)'}), 'Wrong after f(1)')
})

// The program itself, if ROX_PROGRAM names one. build.ts does, with the program that goes into the extension.
// This part needs no prover: Rox says that a list of files is old before it proves anything.
test('a list of the crate\'s files that is old is asked for again', {skip: !process.env.ROX_PROGRAM && 'ROX_PROGRAM names no program'}, async () => {
  const folder = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), 'A crate ')))
  const options: Options = {cwd: folder, storage: folder, extension: path.join(folder, 'no-extension'), executable: process.env.ROX_PROGRAM}
  const never = new AbortController().signal, write = (name: string, text: string) => {
    fs.mkdirSync(path.dirname(path.join(folder, name)), {recursive: true})
    fs.writeFileSync(path.join(folder, name), text)
  }
  try {
    write('Cargo.toml', '[package]\nname = "app"\nversion = "0.1.0"\nedition = "2021"\n')
    write('src/lib.rs', 'mod part;\npub fn half(a: u8) -> u8 { a / 2 }\n')
    write('src/part.rs', 'pub fn third(a: u8) -> u8 { a / 3 }\n')
    const file = path.join(folder, 'src/lib.rs'), text = fs.readFileSync(file, 'utf8')
    // The editor keeps this for as long as lib.rs stays as it is.
    const outline = await adapter.outline({file, text, options, signal: never})
    const taken = async (unsaved: Record<string, string> = {}): Promise<Snapshot> => {
      const {directory, file, names} = await adapter.capture({outline})
      const files = Object.fromEntries(names.map(name => [name, name in unsaved ? Buffer.from(unsaved[name]) : fs.readFileSync(path.join(directory, name))]))
      return {directory, file, files, watched: new Set(), dirty: Object.keys(unsaved).length > 0}
    }
    const first = await taken()
    assert.deepEqual(Object.keys(first.files).sort(), ['../Cargo.toml', 'lib.rs', 'part.rs'])
    const ask = (snapshot: Snapshot) => adapter.check({snapshot, id: 'half', options, signal: never, progress: () => {}})

    // Another file gains a module, and is saved. The kept list doesn't have the new file, and Rox says so at once.
    write('src/part/deep.rs', 'pub fn fifth(a: u8) -> u8 { a / 5 }\n')
    write('src/part.rs', 'pub mod deep;\npub fn third(a: u8) -> u8 { a / 3 }\n')
    const stale = await taken()
    assert.deepEqual(Object.keys(stale.files).sort(), ['../Cargo.toml', 'lib.rs', 'part.rs'], 'the list is asked for again only when it is known to be old')
    const early = await ask(stale)
    assert.match(early.refused.map(place => place.message).join(), /other files than the ones that were listed, so nothing was checked/)
    assert.throws(() => adapter.read(early, stale), /other files than the ones shown here: part\/deep\.rs is a file of the crate now\. Verify again\./)
    const second = await taken()
    assert.deepEqual(Object.keys(second.files).sort(), ['../Cargo.toml', 'lib.rs', 'part.rs', 'part/deep.rs'])

    // The same with a module that only the editor has so far, in text that isn't saved.
    write('src/part/more.rs', 'pub fn sixth(a: u8) -> u8 { a / 6 }\n')
    const unsaved = {'part.rs': 'pub mod deep;\npub mod more;\npub fn third(a: u8) -> u8 { a / 3 }\n'}
    const dirty = await taken(unsaved)
    assert.throws(() => adapter.read(early, dirty), /other files/, 'a report about an earlier list')
    const again = await ask(dirty)
    assert.throws(() => adapter.read(again, dirty), /part\/more\.rs is a file of the crate now/)
    const third = await taken(unsaved)
    assert.deepEqual(Object.keys(third.files).sort(), ['../Cargo.toml', 'lib.rs', 'part.rs', 'part/deep.rs', 'part/more.rs'])

    // And with a module that goes.
    write('src/part.rs', 'pub fn third(a: u8) -> u8 { a / 3 }\n')
    const less = await taken(), without = await ask(less)
    assert.throws(() => adapter.read(without, less), /part\/deep\.rs is no file of the crate now/)
    assert.deepEqual(Object.keys((await taken()).files).sort(), ['../Cargo.toml', 'lib.rs', 'part.rs'])
  } finally {
    fs.rmSync(folder, {recursive: true, force: true})
  }
})

// A build script can turn a module on. With the person's choice to run the scripts, the list has that module's file from
// the first snapshot on. Cargo has to be able to build for Rattle's target here; if it can't, Rox says so.
test('with build scripts, the list of files is made as a check reads the crate', {skip: !process.env.ROX_PROGRAM && 'ROX_PROGRAM names no program'}, async () => {
  const folder = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), 'A crate ')))
  const options: Options = {cwd: folder, storage: folder, extension: path.join(folder, 'no-extension'), executable: process.env.ROX_PROGRAM}
  const write = (name: string, text: string) => {
    fs.mkdirSync(path.dirname(path.join(folder, name)), {recursive: true})
    fs.writeFileSync(path.join(folder, name), text)
  }
  try {
    write('Cargo.toml', '[package]\nname = "scripted"\nversion = "1.0.0"\nedition = "2021"\n[workspace]\n')
    write('Cargo.lock', 'version = 4\n\n[[package]]\nname = "scripted"\nversion = "1.0.0"\n')
    write('build.rs', 'fn main() { println!("cargo:rustc-cfg=fast"); }\n')
    write('src/lib.rs', '#![allow(unexpected_cfgs)]\n#[cfg(fast)]\nmod extra;\npub fn half(a: u8) -> u8 { a / 2 }\n')
    write('src/extra.rs', 'pub fn more() {}\n')
    const file = path.join(folder, 'src/lib.rs'), text = fs.readFileSync(file, 'utf8'), never = new AbortController().signal
    const names = async (set: Options) => (await adapter.capture({outline: await adapter.outline({file, text, options: set, signal: never})})).names
    assert.equal((await names(options)).includes('extra.rs'), false)
    const chosen = await names({...options, buildScripts: true}).catch((error: Error) => error)
    if (chosen instanceof Error) assert.match(String(chosen), /rustup target add/)
    else assert.equal(chosen.includes('extra.rs'), true, JSON.stringify(chosen))
  } finally {
    fs.rmSync(folder, {recursive: true, force: true})
  }
})
