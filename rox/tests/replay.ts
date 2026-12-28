// Optional integration test. Rat works only on an isolated copy of the public archive.
// node rox/tests/replay.ts ROX RAT DEN
import assert from 'node:assert/strict'
import {spawnSync} from 'node:child_process'
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'

const [rox, rat, den] = process.argv.slice(2).map(p => path.resolve(p))
assert.ok(den, 'Pass the Rox and Rat binaries and a Den checkout.')
const shelf = fs.mkdtempSync(path.join(os.tmpdir(), 'rox-replay-'))
const name = 'orleans_nat', version = '0.1.0'
const index = 'index/' + name + '.json'
function run(program: string, args: string[], expected = 0) {
  const result = spawnSync(program, args, {cwd: shelf, encoding: 'utf8'})
  if (result.error) throw result.error
  assert.equal(result.status, expected, result.stderr + result.stdout.slice(0, 500))
  return JSON.parse(result.stdout)
}
try {
  for (const file of [index, 'pkg/' + name + '/' + version + '.tar.gz']) {
    const target = path.join(shelf, file)
    fs.mkdirSync(path.dirname(target), {recursive: true})
    fs.copyFileSync(path.join(den, file), target)
  }
  const receipt = run(rat, ['den', 'replay', shelf, name, version, '--json', '--timeout', '180'])
  fs.writeFileSync(path.join(shelf, 'receipt.json'), JSON.stringify(receipt))
  // Use the local index and local observation log in Rat's info shape. No signer or registry write.
  function inspect(status: string, checks: unknown[]) {
    const info = {...JSON.parse(fs.readFileSync(path.join(shelf, index), 'utf8')), format: 'rat-info-1', checks}
    fs.writeFileSync(path.join(shelf, 'history.json'), JSON.stringify(info))
    const found = run(rox, ['status', 'receipt.json', 'history.json'], status === 'proved' ? 0 : 1)
    assert.equal(found.status, status)
    console.log(name, found.status)
    return found
  }
  inspect('no-observation', [])
  for (const [timeout, expected] of [[180, 'proved'], [1, 'unfinished'], [180, 'proved']] as const) {
    run(rat, ['den', 'reprove', shelf, name + '@' + version, '--json', '--timeout', String(timeout)])
    const checks = JSON.parse(fs.readFileSync(path.join(shelf, 'assets/proofs.json'), 'utf8')).packages[name]
    const found = inspect(expected, checks)
    assert.equal(found.conclusive.result, 'proved')
    assert.equal(found.last_matching_success.inputs.inputs_sha256, receipt.packages[0].inputs.inputs_sha256)
  }
  const result = spawnSync(rat, ['den', 'yank', shelf, name, version, 'test only'], {cwd: shelf, encoding: 'utf8'})
  assert.equal(result.status, 0, result.stderr)
  inspect('withdrawn', JSON.parse(fs.readFileSync(path.join(shelf, 'assets/proofs.json'), 'utf8')).packages[name])
} finally {
  fs.rmSync(shelf, {recursive: true, force: true})
}
