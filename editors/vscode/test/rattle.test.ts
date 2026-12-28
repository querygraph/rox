import assert from 'node:assert/strict'
import fs from 'node:fs/promises'
import os from 'node:os'
import path from 'node:path'
import test from 'node:test'
import {ratCommand} from '../continuous.ts'
import {hash} from '../core/text.ts'
import {packageFolder, problems, snapshot} from '../rattle.ts'

test('a combined extension uses its own Rat with machine settings taking precedence', async t => {
  const root = await fs.mkdtemp(path.join(os.tmpdir(), 'Rox editor '))
  t.after(() => fs.rm(root, {recursive: true, force: true}))
  const rat = path.join(root, 'rat/tool/bin', process.platform === 'win32' ? 'rat.exe' : 'rat')
  assert.equal(await ratCommand(root, ''), 'rat')
  await fs.mkdir(path.dirname(rat), {recursive: true})
  await fs.writeFile(rat, '')
  assert.equal(await ratCommand(root, ''), rat)
  assert.equal(await ratCommand(root, '', root), root)
  assert.equal(await ratCommand(root, root, rat), root)
  await assert.rejects(ratCommand(root, '../untrusted'), /absolute path/)
})

test('Rattle diagnostics need a unique matching saved package and a file in its source map', async t => {
  const folder = await fs.mkdtemp(path.join(os.tmpdir(), 'Rox project '))
  t.after(() => fs.rm(folder, {recursive: true, force: true}))
  const source = path.join(folder, 'src/lib.rt')
  await fs.mkdir(path.dirname(source))
  await fs.mkdir(path.join(folder, 'proofs'))
  await fs.writeFile(source, 'code')
  await fs.writeFile(path.join(folder, 'rat.toml'), 'manifest')
  await fs.writeFile(path.join(folder, 'proofs/a.antt'), 'proof')
  await fs.writeFile(path.join(folder, 'rat.lock'), 'lock')
  await fs.writeFile(path.join(folder, 'src/.cache'), 'hidden')
  const saved = await snapshot(folder)
  assert.equal(await packageFolder(folder, source), folder)
  await assert.rejects(packageFolder(path.dirname(source), source), /rat.toml/)
  assert.equal(saved.digest, hash('proofs/a.antt ' + hash('proof') + '\nrat.toml ' + hash('manifest') + '\nsrc/lib.rt ' + hash('code') + '\n'))
  const place = {file: 'src/lib.rt', line: 1, message: 'open goal'}
  const entry = {inputs: {source_sha256: saved.digest}, result: 'failed',
    places: [place, {...place, line: 0}, {...place, line: 2}, {...place, file: '../lib.rt'}, {...place, file: 'rat.toml'}]}
  assert.deepEqual(problems([entry], saved), [place])
  assert.deepEqual(problems([entry, entry], saved), [])
  assert.deepEqual(problems([{...entry, result: 'unfinished'}], saved), [])
  await fs.writeFile(path.join(folder, 'proofs/a.antt'), 'edited')
  assert.deepEqual(problems([entry], await snapshot(folder)), [])
})
