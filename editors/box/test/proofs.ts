// Test the installed commands with real tools, including the editor's proof reader.
// node editors/box/test/proofs.ts BOX ROX [path to the directory with words/ and bridge/]
// Set BOX_BLOOD, LOX and FTLC to use local tools. The two AnTT kernels must be available.
import assert from 'node:assert/strict'
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import {spawnSync} from 'node:child_process'
import {argumentsFor, evidence} from '../antt.ts'
import type {Companion} from '../antt.ts'
import {bloodFiles} from '../adapter.ts'

const [box, rox, examples] = process.argv.slice(2).map(s => path.resolve(s))
if (!box || !rox) throw Error('Expected the Box and Rox binaries.')
const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'Box and Lox '))
const project = path.join(dir, 'words')
const source = path.join(project, 'words.blood')
const bridge = path.join(dir, 'bridge')
const file = path.join(bridge, 'under.cpp')
const run = (cmd: string, args: string[], expected: number) => {
  const {stdout: out, stderr: err, status, error} = spawnSync(cmd, args, {encoding: 'utf8', timeout: 340_000, maxBuffer: 32 << 20})
  if (error) throw error
  assert.equal(status, expected, args.join(' ') + '\n' + err + '\n' + out.slice(-3000))
  return {out, err, status}
}
const selected = (id = 'words.pair') => ({id, snapshot: {directory: project, file: 'words.blood', dirty: false, watched: new Set<string>(),
  files: Object.fromEntries(bloodFiles(project).map(name => [name, fs.readFileSync(path.join(project, name))]))}})
async function proof(name: string, expected: number, extra?: Companion, replay = false, id = 'words.pair') {
  const before = selected(id)
  const dest = path.join(dir, name)
  const args = argumentsFor(before, dest, replay, extra)
  const checked = await evidence(run(box, args, expected), before, dest, extra)
  assert.deepEqual(before, selected(id))
  const full = JSON.parse(run(rox, ['work', path.join(dest, 'report.json')], 0).out)
  assert.equal(full.tool, 'box-antt')
  assert.equal(full.items.length, Number(expected !== 0))
  if (full.items.length) assert.equal(full.items[0].source.sha256, checked.report.sources['words.blood'])
  console.log(name, replay ? 'replay' : 'build', checked.row.verdict, checked.theorems.join(' '))
  return checked
}
function sites() {
  const check = JSON.parse(run(box, ['check', project, '--json'], 0).out)
  assert.equal(check.verdicts.tool, 'box')
  const ix = check.verdicts.functions.findIndex((f: {function: string}) => f.function === 'words.pair')
  assert.equal(check.verdicts.functions[ix]?.verdict, 'partial')
  const counts = check.functions[ix].checks
  assert.equal(counts.remaining, 0)
  assert.ok(counts.proved > 0)
  console.log('Blood sites', counts)
  return counts
}
const portable = (name: string) => path.join(dir, name, 'verdicts.json')
const work = (name: string) => JSON.parse(run(rox, ['work', portable(name)], 0).out)
const compare = (a: string, b: string, status: number) => JSON.parse(run(rox, ['compare', portable(a), portable(b)], status).out)
try {
  fs.cpSync(examples || path.join(import.meta.dirname, '../../../box-antt/examples'), dir, {recursive: true})
  assert.match(run(box, ['setup'], 0).out, /blood 0\.0\.25\b/)
  // The editor, compiler shim, site report and AnTT must agree on the saved package.
  fs.mkdirSync(path.join(project, '.blood'))
  fs.writeFileSync(path.join(project, '.blood', 'cached.blood'), 'ignored')
  fs.writeFileSync(path.join(project, '.backup.blood'), 'ignored')
  const text = fs.readFileSync(source, 'utf8')
  const before = sites()
  const good = await proof('good', 0)
  assert.equal(good.row.verdict, 'proved')
  assert.equal(work('good').items.length, 0)
  await proof('good', 0, undefined, true)
  fs.writeFileSync(source, text.replace('<< 32', '<< 31'))
  assert.deepEqual(sites(), before)
  const bad = await proof('bad', 1)
  assert.equal(bad.row.verdict, 'refuted')
  assert.match(work('bad').items[0].why[0].message, /a = 1, b = 0/)
  assert.equal(compare('good', 'bad', 1).lost, 2)
  assert.equal(JSON.parse(run(rox, ['compare', path.join(dir, 'good/report.json'), path.join(dir, 'bad/report.json')], 1).out).lost, 2)
  assert.match(run(box, argumentsFor(selected(), good.directory, true), 2).err, /changed|stale/)
  fs.writeFileSync(source, text)
  await proof('good', 0, undefined, true)
  assert.equal(compare('bad', 'good', 0).gained, 2)
  const extra = {spec: path.join(bridge, 'Spec.antt'), proof: path.join(bridge, 'Proof.antt'), cpp: {file, symbol: 'FK::under'}}
  const cpp = fs.readFileSync(file, 'utf8')
  const joint = await proof('agreement', 0, extra)
  assert.ok(joint.inputs.has(file))
  assert.ok(joint.theorems.includes('exact_pair'))
  await proof('agreement', 0, extra, true)
  fs.writeFileSync(file, cpp.replace('<< 32', '<< 31'))
  const lost = await proof('different', 1, extra)
  // Only the equality breaks, and both kernels check the input that shows it.
  assert.equal(lost.embedded, false)
  assert.deepEqual(lost.row.asked.map(q => q.verdict), ['proved', 'proved', 'refuted'])
  assert.ok(lost.theorems.includes('counter_exact_pair'))
  assert.match(lost.row.why[0].message, /\(a = 1, b = 0\) gives 4294967296 .* 2147483648 in Spec\.pair/)
  assert.ok(compare('agreement', 'different', 1).lost > 0)
  fs.writeFileSync(file, cpp)
  await proof('agreement', 0, extra, true)
  console.log('Both source edits detected and both proofs replayed after repair.')
  const oneHot = (name: string, expected: number, replay = false) => proof(name, expected, undefined, replay, 'words.one_hot')
  assert.equal((await oneHot('guarded', 0)).row.verdict, 'proved')
  fs.writeFileSync(source, text.replace('requires n < 8', 'requires n <= 8'))
  const boundary = await oneHot('boundary', 1)
  assert.equal(boundary.row.verdict, 'refuted')
  assert(boundary.theorems.includes('counter_safe_one_hot'))
  assert.match(work('boundary').items[0].why[0].message, /n = 8\)/)
  assert(compare('guarded', 'boundary', 1).lost > 0)
  fs.writeFileSync(source, text)
  await oneHot('guarded', 0, true)
  // Both claims were refuted at the boundary. Rox needs a proved
  // baseline, so compare a fresh repair against the original guarantee.
  await oneHot('repaired', 0)
  assert.equal(compare('guarded', 'repaired', 0).lost, 0)
  console.log('Rox reopened the unsafe shift at n = 8 and recognized the repaired guard.')
} finally {
  fs.rmSync(dir, {recursive: true, force: true})
}
