import assert from 'node:assert/strict'
import fs from 'node:fs/promises'
import os from 'node:os'
import path from 'node:path'
import test from 'node:test'
import {actions} from '../actions.ts'
import {run} from '../core/process.ts'
import {hash} from '../core/text.ts'
import {details, projectFolder, ProjectSession, readProject, requestProject} from '../project.ts'

const repo = path.resolve(import.meta.dirname, '../../..')
const fresh = () => fs.mkdtemp(path.join(os.tmpdir(), 'Rox project '))

test('the picker offers the project commands in every language', async () => {
  const manifest = JSON.parse(await fs.readFile(path.resolve(import.meta.dirname, '../package.json'), 'utf8'))
  for (const file of ['lib.rs', 'post.ml', 'words.blood', 'under.cpp', 'rox.toml', '']) {
    const group = actions(file, manifest.contributes.commands).find(g => g.name.includes('rox.toml'))
    assert.deepEqual(group?.choices.map(c => c.command),
      ['rox.checkProject', 'rox.proveProject', 'rox.replayProject', 'rox.selectClaims', 'rox.showProjectEvidence'])
  }
})

test('the nearest manifest wins inside the workspace and a new check retires the previous one', async t => {
  const root = await fresh()
  t.after(() => fs.rm(root, {recursive: true, force: true}))
  const inner = path.join(root, 'inner')
  await fs.mkdir(inner)
  await fs.writeFile(path.join(root, 'rox.toml'), '')
  await fs.writeFile(path.join(inner, 'rox.toml'), '')
  assert.equal(await projectFolder(root, path.join(inner, 'bridge', 'test.cpp')), inner)
  assert.equal(await projectFolder(root, path.join(root, '..', 'outside')), root)
  await fs.rm(path.join(inner, 'rox.toml'))
  await assert.rejects(projectFolder(inner), /rox.toml/)
  const jobs = new ProjectSession()
  const old = jobs.begin(), next = jobs.begin()
  assert(old.aborted && !next.aborted)
  jobs.invalidate()
  assert(next.aborted)
})

test('CLI and editor agree on selection, stale replay, unsaved refutation, replay and repair',
  {skip: !process.env.ROX_PROGRAM || !process.env.ROX_TEST_RAT}, async t => {
    const tmp = await fresh()
    t.after(() => fs.rm(tmp, {recursive: true, force: true}))
    const cwd = path.join(tmp, 'work')
    const rat = process.env.ROX_TEST_RAT!
    const program = {command: process.env.ROX_PROGRAM!, args: [], cwd,
      env: {...process.env, XDG_CACHE_HOME: path.join(tmp, 'cache'), ROX_TEST_CASE: 'editor'}}
    const jobs = new ProjectSession()
    for (const name of ['bridge', 'words'])
      await fs.cp(path.join(repo, 'box-antt/examples', name), path.join(cwd, name), {recursive: true})
    const manifest = path.join(cwd, 'rox.toml')
    await fs.copyFile(path.join(repo, 'rox/tests/unirox/rox.toml'), manifest)
    const fileName = path.join(cwd, 'bridge/under.cpp')
    const original = await fs.readFile(fileName, 'utf8')
    const edited = original.replace('<< 32', '<< 31')
    assert.notEqual(edited, original)
    const buffers = [{fileName, text: edited}, {fileName: path.join(tmp, 'outside'), text: 'skip me'}]
    const list = await requestProject(program, rat, 'list-claims', [], [], jobs.begin())
    const all = ['pair_checks', 'pair_safe', 'pair_post', 'pair_is_under']
    assert.deepEqual(JSON.parse(list.out).claims.map((c: {name: string}) => c.name), all)
    const draft = (await fs.readFile(manifest, 'utf8')).replace('pair_post', 'new_name')
    const renamed = await requestProject(program, rat, 'list-claims', [], [{fileName: manifest, text: draft}], jobs.begin())
    assert.equal(JSON.parse(renamed.out).manifest_sha256, hash(draft))
    assert.equal(JSON.parse(renamed.out).claims[2].name, 'new_name')
    assert.notEqual(await fs.readFile(manifest, 'utf8'), draft)
    const names = ['pair_safe', 'pair_post']
    const selected = await requestProject(program, rat, 'prove', names, [], jobs.begin())
    const selection = readProject(selected, 'prove', names)
    assert.deepEqual(selection.run.selection, names)
    assert(selection.run.claims.every(c => c.run === 'fresh'))
    assert.throws(() => readProject(selected, 'prove', ['pair_safe']))
    assert.throws(() => readProject(selected, 'check', names))
    assert.throws(() => readProject({...selected, status: 1}, 'prove', names))
    assert.throws(() => readProject({...selected, out: selected.out.replaceAll('words/words.blood', '../foreign')}, 'prove', names))
    const direct = await run({...program, args: ['check', '.', '--json'], env: {...program.env, ROX_RAT: rat}}, '', jobs.begin())
    const checked = readProject(await requestProject(program, rat, 'check', [], [], jobs.begin()), 'check', [])
    assert.deepEqual(checked, JSON.parse(direct.out))
    assert.equal(checked.coverage.proved, 4)
    const stale = await requestProject(program, rat, 'replay', [], buffers, jobs.begin())
    assert.equal(stale.status, 2)
    assert.throws(() => readProject(stale, 'replay', []), /bridge\/under.cpp/)
    const changed = readProject(await requestProject(program, rat, 'check', [], buffers, jobs.begin()), 'check', [])
    assert.equal(changed.exit, 1)
    assert.equal(changed.sources['bridge/under.cpp'], hash(edited))
    const view = details(changed)
    assert.deepEqual(view.rows.map(r => r.name), all)
    assert.deepEqual(view.rows.map(r => r.verdict), ['proved', 'proved', 'proved', 'refuted'])
    assert.equal(view.rows[3].file, 'words/words.blood')
    assert.equal(view.rows[3].line, 4)
    assert.match(view.rows[3].description, /a = 1, b = 0.*4294967296.*2147483648/)
    assert.match(view.lines.join('\n'), /Given a: u32, b: u32/)
    assert.match(view.lines.join('\n'), /Checked by antt-new, antt-proved/)
    const again = readProject(await requestProject(program, rat, 'replay', [], buffers, jobs.begin()), 'replay', [])
    assert.deepEqual(again.verdicts, changed.verdicts)
    for (const op of ['check', 'replay'] as const) {
      const fixed = readProject(await requestProject(program, rat, op, [], [], jobs.begin()), op, [])
      assert.deepEqual(fixed.verdicts, checked.verdicts)
    }
    assert.equal(await fs.readFile(fileName, 'utf8'), original)
    await assert.rejects(fs.access(path.join(tmp, 'outside')))
    const quote = {...program, cwd: path.join(tmp, 'shop')}
    await fs.cp(path.join(repo, 'rox/tests/unirox/vox'), quote.cwd, {recursive: true})
    const rate = path.join(quote.cwd, 'postage/rate.ml')
    const changedFee = [{fileName: rate, text: (await fs.readFile(rate, 'utf8')).replace('< 5000', '< 5001')}]
    const fee = readProject(await requestProject(quote, rat, 'check', [], changedFee, jobs.begin()), 'check', [])
    const issue = details(fee)
    assert.deepEqual(fee.evidence.claims[0].checkers, [])
    assert.match(issue.rows[0].description, /Refuted in the Vox model at \(subtotal = 5000\).*standard\(5000, 499\)/)
    assert(issue.lines.includes('Checked by vox'))
    assert.doesNotMatch(issue.lines.join('\n'), /antt-/)
    const canceled = jobs.begin()
    jobs.invalidate()
    await assert.rejects(requestProject(program, rat, 'check', [], buffers, canceled), {name: 'AbortError'})
  })
