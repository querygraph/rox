import assert from 'node:assert/strict'
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import test from 'node:test'
import {adapter, bloodFiles, parsed} from '../adapter.ts'
import {manifest} from '../core/manifest.ts'
import {hash} from '../core/text.ts'
import type {Options, Snapshot} from '../core/types.ts'
import {checked} from '../core/verdicts.ts'
import type {Report} from '../report.ts'

// Box's own tests keep what `box check --json` writes about each of these packages, from what Blood once said about them.
const tests = path.join(import.meta.dirname, '../../../box/tests'), samples = path.join(tests, 'samples')
const SAMPLES = ['broken', 'forms', 'hidden', 'impls', 'pages', 'pick', 'plain', 'refused', 'wrong']
const kept = (sample: string): Report => JSON.parse(fs.readFileSync(path.join(samples, sample, 'check.json'), 'utf8'))
/** A sample's files as an editor has them when all are saved. */
const shown = (sample: string, file = sample + '.blood') =>
  ({file, files: Object.fromEntries(bloodFiles(path.join(samples, sample)).map(name => [name, fs.readFileSync(path.join(samples, sample, name))]))})
const pages = () => adapter.read(kept('pages'), shown('pages'))
const STAYS = ' The check stays in the program and stops it there if it fails.'

test('each function of the file has the verdict and the line that Box gives it', () => {
  const found = checked(pages(), 'pages.count').functions
  assert.deepEqual(Object.entries(found).map(([id, each]) => [id, each.verdict, each.sentence, each.place]), [
    ['pages.count', 'partial', 'Blood proved 3 of 4 checks in advance, and 1 can stop the program', {file: 'pages.blood', line: 4}],
    ['pages.first', 'open', 'Blood didn\'t prove its 1 check, which can stop the program', {file: 'pages.blood', line: 13}],
    ['pages.twice', 'open', 'Blood didn\'t prove its 1 check, which can stop the program', {file: 'pages.blood', line: 15}],
    ['pages.sheets', 'partial', 'Blood lists no check in it', {file: 'pages.blood', line: 17}]])
  // No sample has a function that Box calls proved: Blood proves checks, and no contract.
  for (const sample of SAMPLES) {
    // Each sample has its functions in one file, which doesn't always have the sample's name.
    const report = kept(sample), result = adapter.read(report, shown(sample, report.verdicts.functions[0].file))
    assert.deepEqual(Object.entries(result.functions).map(([id, each]) => [id, each.verdict]), report.verdicts.functions.map(each => [each.function, each.verdict]), sample)
    assert(!Object.values(result.functions).some(each => each.verdict === 'proved'), sample)
  }
})

test('a check that stays in the program is marked at its line, as a warning', () => {
  const check = (name: string, what: string, line: number, column: number) =>
    ['pages.blood', line, false, 'box', `pages.${name}: Blood didn't prove that the check of ${what} at line ${line}, column ${column} can't fail.${STAYS}`]
  assert.deepEqual(pages().problems.map(p => [p.place.file, p.place.line, p.severe, p.code, p.message]),
    [check('count', 'an addition', 9, 42), check('first', 'a multiplication', 13, 45), check('twice', 'an addition', 15, 27)])
  // Nothing else is marked: not a function that the prover skips, and not one in a package that Blood refuses.
  assert.deepEqual(adapter.read(kept('refused'), shown('refused')).problems, [])
  assert.deepEqual(adapter.read(kept('plain'), shown('plain')).problems, [])
})

test('a function shows what was asked, what its callers owe, and each reason at its place', () => {
  const rows = pages().functions['pages.count'].rows!
  assert.deepEqual(rows.map(row => [row.label, row.icon, row.detail, row.place]), [
    ['the checks that Blood lists in it can\'t fail', 'circle-slash', 'Not proved', undefined],
    ['requires size > 0', 'references', 'Blood checks it at each call', undefined],
    ['Blood didn\'t prove that the check of an addition at line 9, column 42 can\'t fail.' + STAYS, 'warning', 'Line 9', {file: 'pages.blood', line: 9}],
    ['`ensures { n => n >= rows / size }`: Blood doesn\'t say whether it proved this. What it doesn\'t prove of a contract, it checks while the program runs.',
      'info', 'Line 6', {file: 'pages.blood', line: 6}]])
  // A function without a listed check was asked nothing.
  assert.deepEqual(pages().functions['pages.sheets'].rows!.map(row => row.icon), ['info'])
})

test('the view lists every function of the package, also from a file that has none', () => {
  const result = adapter.read(kept('pages'), shown('pages', 'pages_tests.blood'))
  assert.deepEqual(result.functions, {})
  const all = result.rows.find(row => row.label === 'Every function in this package')!.children!
  assert.deepEqual(all.map(row => [row.label, row.icon]), [['pages.count', 'warning'], ['pages.first', 'circle-slash'], ['pages.twice', 'circle-slash'], ['pages.sheets', 'warning']])
  assert(result.rows.at(-1)!.children!.some(row => row.label === 'blood 0.0.24 (store vintage #e480e909)'))
})

test('a package that Blood refuses says why, and has no verdict', () => {
  const result = adapter.read(kept('refused'), shown('refused'))
  assert.deepEqual(Object.values(result.functions).map(each => [each.verdict, each.sentence]), [['unknown', 'Blood refuses the package']])
  assert.match(result.rows[0].label, /^Blood refuses the package: ./)
  assert.equal(result.rows[0].icon, 'error')
})

test('a report about other files is refused', () => {
  const report = kept('pages'), snapshot = shown('pages')
  const other = (files: Record<string, Buffer>) => assert.throws(() => adapter.read(report, {file: 'pages.blood', files}), /other files/)
  other({...snapshot.files, 'pages.blood': Buffer.from('namespace pages\n')})
  other({...snapshot.files, 'more.blood': Buffer.from('')})
  other(Object.fromEntries(Object.entries(snapshot.files).filter(([name]) => name !== 'pages_tests.blood')))
  assert.throws(() => adapter.read({...report, format: 'box-check-2' as 'box-check-1'}, snapshot), /another version/)
  assert.throws(() => adapter.read({...report, verdicts: {...report.verdicts, format: 'verdicts-2' as 'verdicts-1'}}, snapshot), /another version/)
  assert.throws(() => adapter.read({...report, functions: report.functions.slice(1)}, snapshot), /disagrees with itself/)
  assert.throws(() => adapter.read({...report, functions: report.functions.toReversed()}, snapshot), /disagrees with itself/)
})

test('a contract comes with what a person has to read', () => {
  const result = pages(), promise = kept('pages').functions[0].promise!
  const rule = adapter.rule(result, 'pages.count')!
  assert.deepEqual(rule.rows.map(row => row.label), ['pub fn count(rows: u64, size: u64) -> u64', 'requires size > 0', 'ensures { n => n >= rows / size }'])
  assert.deepEqual([rule.digest, rule.contract, rule.title], [promise.digest, {signature: promise.signature, rules: promise.rules}, 'requires size > 0 · ensures { n => n >= rows / size }'])
  assert.match(rule.digest, /^[0-9a-f]{64}$/)
  // A function that states no `requires` and no `ensures` has nothing to approve.
  assert.equal(adapter.rule(result, 'pages.first'), undefined)
  assert.equal(adapter.rule(result, 'pages.none'), undefined)
})

test('the files of a package are those that Box lists', () => {
  for (const sample of SAMPLES) assert.deepEqual(bloodFiles(path.join(samples, sample)), Object.keys(kept(sample).sources), sample)
  const folder = fs.mkdtempSync(path.join(os.tmpdir(), 'box-files-'))
  try {
    for (const name of ['package.blood', 'b/c.blood', '.blood/dep/d.blood', '.hidden.blood', 'b/notes.txt', 'a.blood']) {
      fs.mkdirSync(path.dirname(path.join(folder, name)), {recursive: true})
      fs.writeFileSync(path.join(folder, name), '')
    }
    // A link isn't followed, so nothing outside the folder is read.
    fs.symlinkSync(path.join(folder, 'a.blood'), path.join(folder, 'link.blood'))
    fs.symlinkSync(path.join(folder, 'b'), path.join(folder, 'more'))
    assert.deepEqual(bloodFiles(folder), ['a.blood', 'b/c.blood', 'package.blood'])
    const outline = {format: 'box-functions-1' as const, proof: false as const, source: '', functions: [], folder, file: 'a.blood', files: ['a.blood']}
    assert.deepEqual(adapter.capture({outline}), {directory: folder, file: 'a.blood', names: ['a.blood', 'b/c.blood', 'package.blood']})
  } finally {
    fs.rmSync(folder, {recursive: true, force: true})
  }
})

const options = (more: Partial<Options> = {}): Options => ({cwd: os.tmpdir(), storage: os.tmpdir(), extension: path.join(os.tmpdir(), 'no-extension'), ...more})
const never = new AbortController().signal

test('only saved text is checked, and only a program with a whole path is run', async () => {
  const snapshot: Snapshot = {directory: path.join(samples, 'pages'), ...shown('pages'), watched: new Set(), dirty: true}
  const ask = {snapshot, id: 'pages.count', signal: never, progress: () => {}}
  await assert.rejects(adapter.check({...ask, options: options()}), /Save the package's files first/)
  await assert.rejects(adapter.check({...ask, snapshot: {...snapshot, dirty: false}, options: options({executable: 'box'})}), /absolute path for box\.executable/)
  await assert.rejects(adapter.check({...ask, snapshot: {...snapshot, dirty: false}, options: options({executable: '/nowhere/box', blood: 'blood'})}), /absolute path for box\.blood/)
  await assert.rejects(adapter.setup({options: options({executable: 'box'}), signal: never, progress: () => {}}), /absolute path for box\.executable/)
})

// The program itself, if BOX_PROGRAM names one. build.ts does, with the program that goes into the extension.
test('the program answers the editor with kept answers of Blood', {skip: !process.env.BOX_PROGRAM && 'BOX_PROGRAM names no program'}, async () => {
  const folder = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), 'A package ')))
  const before = {KEPT: process.env.KEPT, KEPT_VERSION: process.env.KEPT_VERSION}
  Object.assign(process.env, {KEPT: path.join(samples, 'pages/answers/0.0.24'), KEPT_VERSION: path.join(samples, 'blood-0.0.24.txt')})
  try {
    for (const name of bloodFiles(path.join(samples, 'pages'))) fs.copyFileSync(path.join(samples, 'pages', name), path.join(folder, name))
    const set = options({executable: process.env.BOX_PROGRAM, blood: path.join(tests, 'kept-blood.sh')})
    const file = path.join(folder, 'pages.blood'), text = fs.readFileSync(file, 'utf8')
    const outline = await adapter.outline({file, text, options: set, signal: never})
    assert.deepEqual(outline.functions.map(f => [f.id, f.shown]), [['pages.count', 'count'], ['pages.first', 'first'], ['pages.twice', 'twice'], ['pages.sheets', 'sheets']])
    assert.deepEqual([outline.folder, outline.file, outline.source], [folder, 'pages.blood', hash(text)])
    // The outline is of the text that the editor shows, saved or not.
    const longer = await adapter.outline({file, text: text + '\nfn more() -> u64 { 1 }\n', options: set, signal: never})
    assert.deepEqual(longer.functions.map(f => f.id).at(-1), 'pages.more')
    const {directory, names} = adapter.capture({outline})
    const snapshot: Snapshot = {directory, file: outline.file, files: Object.fromEntries(names.map(name => [name, fs.readFileSync(path.join(directory, name))])), watched: new Set(), dirty: false}
    const said: string[] = []
    const report = await adapter.check({snapshot, id: 'pages.count', options: set, signal: never, progress: message => said.push(message)})
    assert.deepEqual(report, kept('pages'))
    assert.deepEqual(said, ['Asking Blood what it proved'])
    assert.deepEqual(adapter.read(report, snapshot), pages())
    assert.deepEqual((await adapter.setup({options: set, signal: never, progress: () => {}})).map(row => row.label),
      ['box 0.1.0', 'blood 0.0.24 (store vintage #e480e909), which is a version that this Box was tried with'])
    // A Blood of a version that Box wasn't tried with gets no verdict, and the setup says why.
    const newer = path.join(folder, 'version.txt')
    fs.writeFileSync(newer, 'blood 0.0.27 (store vintage #1)\n')
    process.env.KEPT_VERSION = newer
    const untried = adapter.read(await adapter.check({snapshot, id: 'pages.count', options: set, signal: never, progress: () => {}}), snapshot)
    assert.deepEqual([...new Set(Object.values(untried.functions).map(each => each.verdict + ': ' + each.sentence))], ['unknown: Blood is of a version that this Box wasn\'t tried with'])
    assert.match(untried.rows[0].label, /says `blood 0\.0\.27 \(store vintage #1\)`, and this Box was tried with Blood 0\.0\.24(?: and 0\.0\.25|, 0\.0\.25 and 0\.0\.26)\./)
    await assert.rejects(adapter.setup({options: set, signal: never, progress: () => {}}), /this Box was tried with Blood 0\.0\.24(?: and 0\.0\.25|, 0\.0\.25 and 0\.0\.26)\./)
    // Without Blood there is no report, and the reason is Box's own.
    await assert.rejects(adapter.setup({options: {...set, blood: '/nowhere/blood'}, signal: never, progress: () => {}}), /^Error: Box can't run `\/nowhere\/blood`/)
    // A file in no package has no functions to show.
    const alone = path.join(fs.realpathSync(os.tmpdir()), 'alone-' + process.pid + '.blood')
    await assert.rejects(adapter.outline({file: alone, text: '', options: set, signal: never}), /is in no folder with a package\.blood/)
  } finally {
    Object.assign(process.env, before)
    for (const [name, value] of Object.entries(before)) if (value === undefined) delete process.env[name]
    fs.rmSync(folder, {recursive: true, force: true})
  }
})

test('a stopped Box, a foreign tool or a whole-function success cannot supply a verdict', () => {
  const report = kept('pages'), out = JSON.stringify(report)
  for (const status of [2, 101, null]) assert.throws(() => parsed({status, out, err: ''}, true), /stopped/)
  assert.throws(() => parsed({status: 1, out, err: ''}), /stopped/)
  assert.deepEqual(parsed({status: 1, out, err: ''}, true), report)
  report.verdicts.tool = 'another'
  assert.throws(() => adapter.read(report, shown('pages')), /another version/)
  report.verdicts.tool = 'box'
  report.verdicts.functions[0].verdict = 'proved'
  assert.throws(() => adapter.read(report, shown('pages')), /individual checks/)
})

test('whole-file counts separate sites, empty functions and skipped functions', () => {
  const read = pages()
  assert.equal(read.fileSummary, '3 of 6 listed checks proved · 3 at runtime · 1 with no checks')
  assert.deepEqual(read.rows.find(row => row.label === 'Test files')?.children?.map(row => row.label), ['pages_tests.blood'])
  const report = kept('pages')
  report.functions[0].checks = {proved: 4, remaining: 0}
  assert.throws(() => adapter.read(report, shown('pages')), /counts and verdict/)
  delete report.functions[0].checks
  assert.equal(adapter.read(report, shown('pages')).fileSummary, undefined)
  assert.match(adapter.read(kept('refused'), shown('refused')).fileSummary!, /without an answer/)
})

test('package.json is up to date', () => {
  const at = (name: string) => JSON.parse(fs.readFileSync(path.join(import.meta.dirname, '..', name), 'utf8'))
  assert.deepEqual(at('package.json'), manifest(at('manifest.json')), 'run node build.ts --manifest')
})

test('proved sites cannot carry a stronger question', () => {
  const report = kept('pages')
  adapter.read(report, shown('pages'))
  report.verdicts.functions[0].asked[0].text = 'the result satisfies the postcondition'
  assert.throws(() => adapter.read(report, shown('pages')), /individual checks only/)
})
