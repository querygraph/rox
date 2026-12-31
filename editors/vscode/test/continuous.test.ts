import assert from 'node:assert/strict'
import fs from 'node:fs'
import {fileURLToPath} from 'node:url'
import os from 'node:os'
import path from 'node:path'
import test from 'node:test'
import {adapter} from '../adapter.ts'
import {proofReport, query} from '../continuous.ts'
import type {Tools} from '../core/types.ts'
import type {Judged} from '../report.ts'

test('only Rat shelves with portable reports can be queried', () => {
  for (const name of ['rox:percent-encoding@2.3.2', 'vox:aurox'])
    assert.deepEqual(query(name), ['info', name, '--functions', '--json'])
  for (const name of ['--fresh', 'blood:ferry', 'rox:a --json', 'vox:../a']) assert.throws(() => query(name))
})

test('archived Lox rules show the version, repeat request and complete conditions', {skip: !process.env.ROX_PROGRAM}, async t => {
  const before = fileURLToPath(new URL('../../../rox/tests/lox/before.json', import.meta.url))
  const after = fileURLToPath(new URL('../../../rox/tests/lox/after.json', import.meta.url))
  const commands = new Map<string, () => Promise<void>>()
  const errors: string[] = []
  const choices: {description: string, detail: string, job: {given: string[]}}[] = []
  let file = before
  let title = ''
  adapter.commands({
    register: (name: string, run: () => Promise<void>) => commands.set(name, run),
    options: () => ({cwd: process.cwd(), executable: process.env.ROX_PROGRAM, extension: process.cwd()}),
    window: {
      showOpenDialog: () => [{scheme: 'file', fsPath: file}],
      showQuickPick: (items: typeof choices, opts: {title: string}) => { choices.push(...items); title = opts.title },
      showErrorMessage: (message: string) => errors.push(message)
    }
  } as unknown as Tools<Judged>)
  const review = commands.get('reviewReport')!
  await review()
  assert.match(title, /^Lox version unknown ·/)
  assert.match(choices.shift()!.description, /^to be repeated · volume.cpp:4$/)
  await commands.get('compareReports')!()
  assert.match(errors.shift() || '', /Lox version unknown.*to be repeated/)
  file = after
  await review()
  assert.match(choices.shift()!.description, /^refuted ·/)

  const condition = 'parameter 1 denotes a live, initialized object with stable contents'
  const temp = fs.mkdtempSync(path.join(os.tmpdir(), 'rox-assessment-'))
  t.after(() => fs.rmSync(temp, {recursive: true, force: true}))
  const report = JSON.parse(fs.readFileSync(before, 'utf8'))
  report.functions[0].rule.contract.domain = [condition]
  report.functions[0].given = report.verdicts.functions[0].given = [condition]
  file = path.join(temp, 'reference.json')
  fs.writeFileSync(file, JSON.stringify(report))
  await review()
  assert.deepEqual(errors, [])
  assert.equal(choices.length, 1)
  assert.deepEqual(choices[0].job.given, [condition])
  assert.ok(choices[0].detail.includes(condition))
  assert.match(choices.shift()!.description, /^to be repeated ·/)

  report.lox = {version: '0.1.1', commit: null}
  fs.writeFileSync(file, JSON.stringify(report))
  await review()
  assert.match(title, /^Lox 0\.1\.1 \(commit unknown\)/)
  assert.ok(choices[0].detail.includes(condition))
  assert.match(choices.shift()!.description, /^proved under conditions ·/)

  for (const [name, expected] of [
    [process.env.ROX_TEST_LOX_PROVED, 'proved under conditions'],
    [process.env.ROX_TEST_LOX_REFUTED, 'refuted']
  ] as const) {
    if (!name) continue
    file = name
    await review()
    assert.deepEqual(errors, [])
    assert.equal(choices.length, 1)
    assert.deepEqual(choices[0].job.given, [condition])
    assert.ok(choices[0].detail.includes(condition))
    assert.ok(choices.shift()!.description.startsWith(expected + ' · '))
  }
})

test('Box explains an unknown precondition even with checked terms', {skip: !process.env.ROX_PROGRAM}, async t => {
  const captured = fileURLToPath(new URL('../../../rox/tests/box/unknown.json', import.meta.url))
  const temp = fs.mkdtempSync(path.join(os.tmpdir(), 'rox-unknown-'))
  t.after(() => fs.rmSync(temp, {recursive: true, force: true}))
  const portable = path.join(temp, 'verdicts.json')
  const commands = new Map<string, () => Promise<void>>()
  const errors: string[] = []
  const choices: {description: string, detail: string, job: {preserve: unknown[]}}[] = []
  let file = captured
  adapter.commands({
    register: (name: string, run: () => Promise<void>) => commands.set(name, run),
    options: () => ({cwd: process.cwd(), executable: process.env.ROX_PROGRAM, extension: process.cwd()}),
    window: {
      showOpenDialog: () => [{scheme: 'file', fsPath: file}],
      showQuickPick: (items: typeof choices) => { choices.push(...items) },
      showErrorMessage: (message: string) => errors.push(message)
    }
  } as unknown as Tools<Judged>)
  for (const source of [captured, process.env.ROX_TEST_BOX_UNKNOWN]) {
    if (!source) continue
    const report = JSON.parse(fs.readFileSync(source, 'utf8'))
    const row = report.verdicts.functions[0]
    fs.writeFileSync(portable, JSON.stringify(report.verdicts))
    for (const name of [source, portable]) {
      file = name
      await commands.get('reviewReport')!()
      assert.deepEqual(errors, [])
      assert.equal(choices.length, 1)
      const item = choices.shift()!
      assert.match(item.description, /^unknown ·/)
      assert.deepEqual(item.job.preserve, [])
      assert.ok(item.detail.startsWith(row.why[0].message))
      assert.match(item.detail, /found no input that meets it/)
      assert.ok(item.detail.includes(row.asked[0].text))
    }
    const stopped = structuredClone(report.verdicts)
    stopped.functions[0].why = [{...row.why[0], cause: 'AnTT unavailable or refused a proof', message: 'docker exceeded 19 seconds'}]
    fs.writeFileSync(portable, JSON.stringify(stopped))
    file = portable
    await commands.get('reviewReport')!()
    assert.deepEqual(errors, [])
    assert.equal(choices.length, 1)
    const timeout = choices.shift()!
    assert.match(timeout.description, /^unknown ·/)
    assert.match(timeout.detail, /The check was stopped after 19 seconds, so nothing is said about this claim\. Try again when the computer is less busy\./)
    assert.ok(timeout.detail.includes(row.asked[0].text))
    assert.deepEqual(timeout.job.preserve, [])
    // A partial result still cannot preserve any proved term when Box
    // says it has no answer about the existence of an input.
    row.verdict = 'partial'
    row.asked[0].verdict = 'proved'
    fs.writeFileSync(portable, JSON.stringify(report.verdicts))
    file = portable
    await commands.get('reviewReport')!()
    assert.equal(choices.length, 0)
    assert.match(errors.shift() || '', /Inconsistent Box report/)
  }
  file = path.join(path.dirname(captured), 'legacy.json')
  await commands.get('reviewReport')!()
  assert.deepEqual(errors, [])
  assert.match(choices[0].description, /^to be repeated ·/)
  assert.match(choices[0].detail, /whether any input meets the precondition/)
  assert.deepEqual(choices.shift()!.job.preserve, [])
  await commands.get('compareReports')!()
  assert.match(errors.shift() || '', /Box .*to be repeated/)
  const unmarked = JSON.parse(fs.readFileSync(file, 'utf8'))
  const given = unmarked.verdicts.functions[0].given.filter((s: string) => !s.includes('Box found no input'))
  unmarked.verdicts.functions[0].given = given
  file = portable
  for (const data of [unmarked, unmarked.verdicts]) {
    fs.writeFileSync(file, JSON.stringify(data))
    await commands.get('reviewReport')!()
    assert.match(choices[0].description, /^to be repeated ·/)
    assert.deepEqual(choices[0].job.preserve, [])
    assert.match(choices.shift()!.detail, /Box revision unknown.*every element/)
  }
  const mixed = JSON.parse(fs.readFileSync(new URL('../../../box-antt/tests/reports/shift31.json', import.meta.url), 'utf8'))
  mixed.functions[0].given.push(given.find((s: string) => s.includes(': Box assumes the clause')))
  fs.writeFileSync(file, JSON.stringify(mixed))
  await commands.get('reviewReport')!()
  assert.deepEqual(errors, [])
  assert.match(choices[0].description, /^refuted ·/)
  assert.deepEqual(choices[0].job.preserve, [])
  assert.ok(choices[0].detail.startsWith(mixed.functions[0].why[0].message))
  assert.match(choices.shift()!.detail, /Box revision unknown.*every element/)
})

test('package checks separate blocked, failed, stopped and successful runs', () => {
  for (const [result, exit] of [['blocked', 1], ['failed', 1], ['unfinished', 2], ['proved', 0]] as const) {
    const item = {name: 'pkg', version: '1.0.0', result, proved: result === 'proved', cached: false}
    const text = JSON.stringify({format: 'rat-prove-1', packages: [item]})
    assert.equal(proofReport(text, exit, '', true).report.packages[0].result, result)
    assert.throws(() => proofReport(text, exit ? 0 : 2, ''))
    assert.throws(() => proofReport(text.replace('prove-1', 'trial-1'), exit, ''))
    assert.throws(() => proofReport(text.replace('"cached":false', '"cached":true'), exit, '', true))
  }
})

test('review runs the CLI on the checked snapshot and never approves a claim', {skip: !process.env.ROX_PROGRAM}, async () => {
  const {report, verdicts, files} = JSON.parse(fs.readFileSync(new URL('../../../rox/tests/verdicts.json', import.meta.url), 'utf8'))
  const snapshot = {file: Object.keys(files)[0], files: Object.fromEntries(Object.entries(files).map(([name, text]) => [name, Buffer.from(String(text))]))}
  const read = () => adapter.read({...report, verdicts, verdicts_folder: 'src'}, snapshot)
  let result = read()
  const commands = new Map<string, () => Promise<void>>()
  let choices: {job: {verdict: string}}[] = []
  const errors: string[] = []
  adapter.commands({
    register: (name: string, run: () => Promise<void>) => commands.set(name, run),
    current: () => ({result}),
    options: () => ({cwd: process.cwd(), executable: process.env.ROX_PROGRAM, extension: process.cwd()}),
    window: {showQuickPick: (items: typeof choices) => { choices = items }, showErrorMessage: (msg: string) => errors.push(msg)}
  } as unknown as Tools<Judged>)
  await commands.get('reviewCurrent')!()
  assert.match(errors.shift() || '', /refused/)
  assert.equal(choices.length, 0)
  // The old fixture contains a refused dependency. Keep only the functions
  // that were actually checked without it for the successful review.
  const included = verdicts.functions.map((f: {why: {file: string}[]}) => !f.why.some(w => w.file === 'src/b.rs'))
  report.refused = []
  report.functions = report.functions.filter((_: unknown, i: number) => included[i])
  verdicts.functions = verdicts.functions.filter((_: unknown, i: number) => included[i])
  result = read()
  await commands.get('reviewCurrent')!()
  assert.deepEqual(errors, [])
  assert.equal(choices.length, verdicts.functions.filter((f: {verdict: string}) => f.verdict !== 'proved').length)
  assert.equal(choices[0].job.verdict, 'refuted')
})
