// Run a real loss and recovery through both programs. No writes to the example or to a user's project.
// BOX_BLOOD=/path/to/blood node box/tests/continuous.ts /path/to/box /path/to/rox [extracted/example]
import assert from 'node:assert/strict'
import {spawnSync} from 'node:child_process'
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'

if (![4, 5].includes(process.argv.length)) throw Error('Name the Box and Rox executables and optionally the pages example folder.')
const [box, rox, example] = process.argv.slice(2).map(file => path.resolve(file))
const folder = fs.mkdtempSync(path.join(os.tmpdir(), 'Box to Rox '))
const sample = example || path.join(import.meta.dirname, 'samples/pages')
const saved = (name: string) => path.join(folder, name)
function run(program: string, args: string[], status: number) {
  const result = spawnSync(program, args, {cwd: folder, encoding: 'utf8', timeout: 300_000})
  if (result.error) throw result.error
  assert.equal(result.status, status, result.stderr || result.stdout)
  return JSON.parse(result.stdout)
}

try {
  fs.copyFileSync(path.join(sample, 'package.blood'), saved('package.blood'))
  const text = fs.readFileSync(path.join(sample, 'pages.blood'), 'utf8')
  const full = text.slice(0, text.indexOf('/// The first row'))
  const simple = full.replace('if rows % size == 0 { whole } else { whole + 1 }', 'whole')
  assert.notEqual(full, simple)
  function record(name: string, body: string, proved: boolean) {
    fs.writeFileSync(saved('pages.blood'), body)
    const report = run(box, ['verdicts', '.'], proved ? 0 : 1)
    assert.equal(report.functions.length, 1)
    const f = report.functions[0]
    assert.equal(f.function, 'pages.count')
    assert.equal(f.verdict, 'partial')
    assert.equal(f.asked[0].verdict, proved ? 'proved' : 'open')
    fs.writeFileSync(saved(name), JSON.stringify(report))
    const work = run(rox, ['work', name], 0)
    assert.equal(work.tool, 'box')
    assert.equal(work.items.length, 1)
    const job = work.items[0]
    assert.deepEqual([job.open.length, job.preserve.length], proved ? [0, 1] : [1, 0])
    assert.equal(fs.readFileSync(saved('pages.blood'), 'utf8'), body)
  }
  record('before.json', simple, true)
  record('after.json', full, false)
  const lost = run(rox, ['compare', 'before.json', 'after.json'], 1)
  assert.equal(lost.passed, false)
  assert.equal(lost.lost, 1)
  assert(lost.changes.some((c: {function: string, claim: string, lost: boolean}) => c.function === 'pages.count' && c.claim && c.lost))
  record('restored.json', simple, true)
  // The intermediate report retains no proved claim. Keep the independent baseline through the whole repair.
  const recovered = run(rox, ['compare', 'before.json', 'restored.json'], 0)
  assert.equal(recovered.passed, true)
  assert.deepEqual([recovered.proved_before, recovered.proved_after, recovered.lost], [1, 1, 0])
  assert.deepEqual(recovered.changes, [])
  console.log('pages.count · listed checks proved → open → proved · whole function partial throughout')
} finally {
  fs.rmSync(folder, {recursive: true, force: true})
}
