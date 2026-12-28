import assert from 'node:assert/strict'
import fs from 'node:fs'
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
