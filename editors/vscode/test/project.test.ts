import assert from 'node:assert/strict'
import fs from 'node:fs/promises'
import os from 'node:os'
import path from 'node:path'
import test from 'node:test'
import {actions} from '../actions.ts'
import {Approvals} from '../core/approvals.ts'
import type {Approval} from '../core/types.ts'
import {run} from '../core/process.ts'
import {hash} from '../core/text.ts'
import {details, projectFolder, ProjectInputs, ProjectSession, readProject, requestProject} from '../project.ts'
import type {Report} from '../project.ts'
import {decision, exportDecisions, reviewStore, statementText} from '../project-review.ts'
import {compareStatements, fromExport} from '../project-diff.ts'
import {changedFiles, claimFiles, previousText, reviewFiles} from '../project-files.ts'

const repo = path.resolve(import.meta.dirname, '../../..')
const fresh = () => fs.mkdtemp(path.join(os.tmpdir(), 'Rox project '))

test('a Box timeout explains only the affected claim and preserves the original reason', () => {
  const first = 'position', second = 'position_safe'
  const message = first + ' · docker exceeded 120 seconds'
  const report: Report = {
    format: 'rox-claims-1', exit: 2, sources: {}, statements: [],
    run: {operation: 'prove', selection: [first, second], claims: [first, second].map(name => ({name, run: 'fresh'}))},
    coverage: {declared: 2, requested: 2, proved: 0},
    verdicts: {functions: [{why: [{message}, {message: second + ' · No model for this function.'}]}]},
    evidence: {claims: [first, second].map(name => ({
      name, owner: 'box', units: ['next'], kind: 'postcondition', source: {file: 'ring.blood', line: 4},
      verdict: 'unknown', statement: 'Index in bounds', given: [], checkers: []
    }))}
  }
  const view = details(report)
  assert.match(view.rows[0].description, /^position · The check was stopped after 120 seconds/)
  assert.equal(view.rows[0].verdict, 'unknown')
  assert.equal(view.rows[1].description, second + ' · No model for this function.')
  assert.equal(report.verdicts.functions[0].why[0].message, message)
})

test('a local decision survives reopening, and forgetting supersedes a legacy approval', async t => {
  const dir = await fresh()
  t.after(() => fs.rm(dir, {recursive: true, force: true}))
  const old = {digest: 'a'.repeat(64), sources: {}}
  const open = () => new Approvals(reviewStore(dir, {get: () => old}), 'unirox')
  const current = open()
  const file = '/work/rox.toml', name = 'pair_safe'
  assert.deepEqual(current.get(file, name), old)
  const next = {digest: 'b'.repeat(64), contract: {name}}
  await current.approve(file, name, next, {files: {}})
  const again = open()
  assert.equal(again.get(file, name)?.digest, next.digest)
  await again.forget(file, name)
  assert.equal(current.get(file, name), undefined)
  assert.equal(open().get(file, name), undefined)
  assert.deepEqual(await fs.readdir(path.join(dir, 'reviews')), [hash(current.key(file, name)) + '.json'])
})

test('the picker offers the project commands in every language', async () => {
  const manifest = JSON.parse(await fs.readFile(path.resolve(import.meta.dirname, '../package.json'), 'utf8'))
  for (const file of ['lib.rs', 'post.ml', 'words.blood', 'under.cpp', 'bridge/Proof.antt', 'rox.toml', '']) {
    const group = actions(file, manifest.contributes.commands).find(g => g.name.includes('rox.toml'))
    assert.deepEqual(group?.choices.map(c => c.command),
      ['rox.checkProject', 'rox.proveProject', 'rox.replayProject', 'rox.selectClaims',
        ...(file && file !== 'rox.toml' ? ['rox.selectFileClaims', 'rox.compareProjectFile'] : []),
        'rox.reviewProjectClaim', 'rox.showProjectEvidence', 'rox.exportProjectReviews'])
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

test('delayed workspace creation events must agree with the inputs checked by Rox', async t => {
  const root = await fresh()
  t.after(() => fs.rm(root, {recursive: true, force: true}))
  const manifest = path.join(root, 'Cargo.toml'), source = path.join(root, 'src/lib.rs')
  await fs.mkdir(path.dirname(source))
  await fs.writeFile(manifest, '[package]')
  await fs.writeFile(source, 'n / 2')
  const inputs = new ProjectInputs(root)
  const sources = {'Cargo.toml': hash('[package]'), 'src/lib.rs': hash('n / n')}
  const overlay = (file: string) => file === source ? 'n / n' : undefined
  for (const file of [manifest, source, manifest]) assert(await inputs.created(file))
  await inputs.verify(sources, overlay)
  assert(await inputs.created(manifest))
  assert.equal(await inputs.created(path.join(root, '..', 'outside')), false)
  assert.equal(await inputs.created(path.join(root, 'build.rs')), false)
  await fs.writeFile(manifest, '[changed]')
  assert.equal(await inputs.created(manifest), false)
  const edited = new ProjectInputs(root)
  await edited.created(manifest)
  await assert.rejects(edited.verify(sources, overlay), /source changed/)
  await fs.rm(manifest)
  assert.equal(await inputs.created(manifest), false)
})

test('a delayed folder tree matches the saved files beneath an unsaved precondition', async t => {
  const root = await fresh()
  t.after(() => fs.rm(root, {recursive: true, force: true}))
  const dir = path.join(root, 'words')
  const source = path.join(dir, 'words.blood')
  const manifest = path.join(root, 'rox.toml')
  const pkg = path.join(dir, 'package.blood')
  await fs.mkdir(dir)
  await fs.writeFile(manifest, 'manifest')
  await fs.writeFile(pkg, 'package')
  await fs.writeFile(source, 'ensures { r => r > n }')
  const dirty = 'requires n < 100\nensures { r => r > n }'
  const overlay = (file: string) => file === source ? dirty : undefined
  const sources = {'rox.toml': hash('manifest'), 'words/package.blood': hash('package'), 'words/words.blood': hash(dirty)}
  const input = new ProjectInputs(root)
  const paths = ['rox.toml', 'words/words.blood']
  await input.remember(paths)
  const batch = [root, manifest, dir, pkg, source]
  for (const file of batch) assert(await input.created(file))
  const files = await input.verify(sources, overlay, new Set(paths))
  assert.equal(files.get(paths[1])?.toString(), dirty)
  for (const file of batch) assert(await input.created(file))
  const replaced = new ProjectInputs(root)
  await replaced.remember(paths)
  await replaced.created(source)
  await fs.rename(source, source + '.old')
  await fs.copyFile(source + '.old', source)
  assert.equal(await input.created(source), false)
  assert.equal(await input.created(dir), false)
  await assert.rejects(replaced.verify(sources, overlay), /words\/words.blood/)
  const other = path.join(root, 'other')
  await fs.mkdir(other)
  assert.equal(await input.created(other), false)
  assert.equal(await input.created(root), false)
})

test('a new input or a link invalidates the pending project report', async t => {
  const root = await fresh()
  t.after(() => fs.rm(root, {recursive: true, force: true}))
  const source = path.join(root, 'src/lib.rs'), script = path.join(root, 'build.rs')
  await fs.mkdir(path.dirname(source))
  await fs.writeFile(source, 'n / 2')
  const sources = {'src/lib.rs': hash('n / 2')}
  const inputs = new ProjectInputs(root)
  await fs.writeFile(script, 'fn main() {}')
  await inputs.created(script)
  await assert.rejects(inputs.verify(sources, () => undefined), /project changed/)
  const published = new ProjectInputs(root)
  await published.verify(sources, () => undefined)
  await fs.rename(path.dirname(source), path.join(root, 'other'))
  await fs.symlink('other', path.dirname(source), 'dir')
  assert.equal(await published.created(source), false)
  const linked = new ProjectInputs(root)
  await linked.created(source)
  await assert.rejects(linked.verify(sources, () => undefined), /project changed/)
})

test('delayed events for unselected declarations must still match the original files', async t => {
  const root = await fresh()
  t.after(() => fs.rm(root, {recursive: true, force: true}))
  const input = new ProjectInputs(root)
  const cpp = path.join(root, 'bridge/under.cpp')
  const proof = path.join(root, 'bridge/Proof.antt')
  await fs.mkdir(path.dirname(cpp))
  await fs.writeFile(cpp, '<< 32')
  await fs.writeFile(proof, 'proof')
  await fs.writeFile(path.join(root, 'rox.toml'), 'manifest')
  await input.remember(['bridge/under.cpp', 'bridge/Proof.antt', 'bridge/new.h', '../outside'])
  assert(await input.created(cpp))
  assert(await input.created(proof))
  const sources = {'rox.toml': hash('manifest')}
  await input.verify(sources, () => undefined)
  assert(await input.created(cpp))
  const changed = new ProjectInputs(root)
  await changed.remember(['bridge/under.cpp'])
  assert(await changed.created(cpp))
  await fs.writeFile(cpp, '<< 31')
  await assert.rejects(changed.verify(sources, () => undefined), /bridge\/under.cpp/)
  assert.equal(await input.created(cpp), false)
  await fs.rename(proof, proof + '.old')
  await fs.writeFile(proof, 'proof')
  assert.equal(await input.created(proof), false)
  const added = path.join(root, 'bridge/new.h')
  await fs.writeFile(added, 'declaration')
  assert.equal(await input.created(added), false)
})

test('a conditional claim shows what the kernels checked and what Box computed',
  {skip: !process.env.ROX_PROGRAM || !process.env.ROX_TEST_RAT}, async t => {
    const tmp = await fresh()
    t.after(() => fs.rm(tmp, {recursive: true, force: true}))
    const root = path.join(tmp, 'conditional')
    await fs.cp(path.join(repo, 'rox/tests/unirox/conditional'), root, {recursive: true})
    const program = {command: process.env.ROX_PROGRAM!, args: [], cwd: root,
      env: {...process.env, XDG_CACHE_HOME: path.join(tmp, 'cache'), ROX_TEST_CASE: 'editor'}}
    const fileName = path.join(root, 'words/words.blood')
    const original = await fs.readFile(fileName, 'utf8')
    const jobs = new ProjectSession()
    const run = async (op: 'check' | 'replay', text = original) =>
      readProject(await requestProject(program, process.env.ROX_TEST_RAT!, op, [], [{fileName, text}], jobs.begin()), op, [])
    const checked = await run('check')
    const store = new Approvals(reviewStore(tmp, {get: () => undefined}), 'unirox')
    const rule = checked.statements[0]
    assert(rule.digest)
    await store.approve(path.join(root, 'rox.toml'), rule.name, {digest: rule.digest, contract: rule.contract}, {files: {}})
    assert.match(statementText(store, {root, report: checked}, 0), /Statement review · approved[\s\S]*if the function returns normally/)
    const file = path.join(tmp, 'approvals.json')
    const baseline = exportDecisions(store, {root, report: checked}, file)
    const weaker = await run('check', original.replace('r > n', 'r >= n'))
    const current = weaker.statements[0]
    assert.equal(weaker.exit, 0)
    assert.equal(decision(store, root, current), 'changed')
    const saved = store.get(path.join(root, 'rox.toml'), rule.name)
    const diff = compareStatements(saved, current)
    assert.match(diff.before, /ensures \{ r => r > n \}/)
    assert.match(diff.after, /ensures \{ r => r >= n \}/)
    assert.doesNotMatch(diff.after, /r > n/)
    assert.doesNotMatch(statementText(store, {root, report: weaker}, 0), /"statement":/)
    assert.deepEqual(fromExport(root, file, baseline, current), diff)
    const parsed = JSON.parse(baseline)
    const row = parsed.rules[0]
    row.contract = Object.fromEntries(Object.entries(row.contract).reverse())
    assert.deepEqual(fromExport(root, file, JSON.stringify(parsed), current), diff)
    row.contract.statement = current.contract.statement
    assert.throws(() => fromExport(root, file, JSON.stringify(parsed), current), /valid approval/)
    delete row.contract
    assert.throws(() => fromExport(root, file, JSON.stringify(parsed), current), /digest alone/)
    assert.throws(() => fromExport(root, path.join(root, 'sub', 'a.json'), baseline, current), /valid approval/)
    assert.throws(() => fromExport(root, file, baseline, {...current, name: 'missing'}), /no decision/)
    assert.throws(() => compareStatements({...saved!, digest: 'f'.repeat(64)}, current), /claim and digest/)
    assert.throws(() => compareStatements(saved, {...current, digest: null}), /unknown/)
    const future = {...rule.contract, v2: 'another requirement'}
    assert.throws(() => compareStatements({contract: future, digest: hash(JSON.stringify(future))}, current), /all fields/)
    assert.equal(decision(store, root, current), 'changed')
    const edited = original.replace('r > n', 'r != 10')
    const report = await run('check', edited)
    assert.equal(report.exit, 1)
    assert.equal(decision(store, root, report.statements[0]), 'changed')
    const view = details(report)
    assert.equal(view.rows[0].verdict, 'refuted')
    assert.match(view.rows[0].description, /normal return.*failed postcondition at \(n = 9\)\. Box computed result = 10\./)
    for (const text of [view.lines.join('\n'), statementText(store, {root, report}, 0)]) {
      assert.match(text, /Normal return and failed clause checked by antt-new, antt-proved/)
      assert.match(text, /Box computed result = 10/)
    }
    assert.deepEqual((await run('replay', edited)).verdicts, report.verdicts)
    assert.equal(decision(store, root, (await run('check')).statements[0]), 'approved')
    assert.equal(await fs.readFile(fileName, 'utf8'), original)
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
    for (const unavailable of [path.join(tmp, 'absent-rat'), rat]) {
      const client = {...program, env: {...program.env, ROX_TEST_CASE: 'old-rat'}}
      const failure = await requestProject(client, unavailable, 'check', [], [], jobs.begin())
      assert.equal(failure.status, 2)
      assert.throws(() => readProject(failure, 'check', []), /ROX_RAT.*rox\.ratExecutable.*list-claims/)
      assert.doesNotMatch(failure.out, /'clean'/)
      assert.equal((await requestProject(client, unavailable, 'list-claims', [], [], jobs.begin())).out, list.out)
    }
    const all = ['pair_checks', 'pair_safe', 'pair_post', 'pair_is_under']
    assert.deepEqual(JSON.parse(list.out).claims.map((c: {name: string}) => c.name), all)
    for (const path of ['bridge/under.cpp', 'bridge/Spec.antt', 'bridge/Proof.antt']) {
      const related = JSON.parse((await requestProject(program, rat, 'list-claims', [], [], jobs.begin(), path)).out)
      assert.deepEqual(related.claims.map((c: {name: string}) => c.name), ['pair_is_under'])
      assert.equal(related.declared, 4)
    }
    const draft = (await fs.readFile(manifest, 'utf8')).replace('pair_post', 'new_name')
    const renamed = await requestProject(program, rat, 'list-claims', [], [{fileName: manifest, text: draft}], jobs.begin())
    assert.equal(JSON.parse(renamed.out).manifest_sha256, hash(draft))
    assert.equal(JSON.parse(renamed.out).claims[2].name, 'new_name')
    assert.notEqual(await fs.readFile(manifest, 'utf8'), draft)
    const names = ['pair_safe', 'pair_post']
    const selected = await requestProject(program, rat, 'prove', names, [], jobs.begin())
    const selection = readProject(selected, 'prove', names)
    assert.deepEqual(selection.run.selection, names)
    assert.deepEqual(selection.coverage.units, {declared: 2, selected: 1, names: ['pair'], without_claim: []})
    assert(details(selection).lines.includes('Selected claims mention 1 of 2 units declared in rox.toml.'))
    const impossible = structuredClone(selection)
    impossible.coverage.units!.names = ['under']
    assert.throws(() => readProject({...selected, out: JSON.stringify(impossible)}, 'prove', names), /coverage/)
    assert(selection.run.claims.every(c => c.run === 'fresh'))
    assert.throws(() => readProject(selected, 'prove', ['pair_safe']))
    assert.throws(() => readProject(selected, 'check', names))
    assert.throws(() => readProject({...selected, status: 1}, 'prove', names))
    assert.throws(() => readProject({...selected, out: selected.out.replaceAll('words/words.blood', '../foreign')}, 'prove', names))
    const direct = await run({...program, args: ['check', '.', '--json'], env: {...program.env, ROX_RAT: rat}}, '', jobs.begin())
    const checked = readProject(await requestProject(program, rat, 'check', [], [], jobs.begin()), 'check', [])
    assert.deepEqual(checked, JSON.parse(direct.out))
    assert.equal(checked.coverage.proved, 4)
    assert(details(checked).lines.includes('Blood checks · 2 proved · 0 remaining'))
    const old = new Map<string, Approval>()
    const approvals = new Approvals({get: key => old.get(key), update: (key, value) => value ? old.set(key, value) : old.delete(key)}, 'unirox')
    const state = {root: cwd, report: checked}
    const rule = checked.statements[3]
    assert(rule.digest)
    assert.equal(decision(approvals, cwd, rule), 'new')
    const file = path.join(cwd, 'approved-claims.json')
    assert.throws(() => exportDecisions(approvals, state, file), /No current/)
    assert.throws(() => exportDecisions(approvals, state, path.join(tmp, 'other', 'review.json')), /parent folder/)
    const external = {digest: rule.digest, contract: rule.contract, sources: {}, elsewhere: true as const}
    old.set(approvals.key(manifest, rule.name), external)
    assert.notEqual(decision(approvals, cwd, rule), 'approved')
    assert.throws(() => exportDecisions(approvals, state, file), /No current/)
    const files = await new ProjectInputs(cwd).verify(checked.sources, () => undefined, new Set(claimFiles(rule)))
    const withText = {...state, files}
    const reviewed = reviewFiles(withText, rule)
    const proof = 'bridge/Proof.antt'
    assert.deepEqual(Object.keys(reviewed).sort(), [proof, 'bridge/Spec.antt', 'bridge/under.cpp', 'words/words.blood'])
    assert.deepEqual(Object.keys(reviewFiles(withText, checked.statements[0])), ['words/words.blood'])
    assert.throws(() => reviewFiles({...state, files: new Map([[proof, Buffer.from('stale')]])}, rule), /checked text/)
    approvals.approve(manifest, rule.name, {digest: rule.digest, contract: rule.contract}, {files: reviewed})
    const local = approvals.get(manifest, rule.name)!
    assert.match(previousText(local, proof)!, /pub proof_pair/)
    assert.equal(previousText({...local, elsewhere: true}, proof), undefined)
    assert.equal(previousText({digest: rule.digest, sources: {}}, proof), undefined)
    assert.deepEqual(changedFiles(state, rule, local), [])
    const revised = structuredClone(checked)
    revised.sources[proof] = hash('another proof of this statement')
    const editedProof = {root: cwd, report: revised}
    assert.deepEqual(changedFiles(editedProof, rule, local), [proof])
    assert.match(statementText(approvals, editedProof, 3), /Files changed since approval\nbridge\/Proof.antt\nThe statement still matches/)
    assert.equal(decision(approvals, cwd, revised.statements[3]), 'approved')
    const unsaved = 'an unsaved theorem'
    const overlay = await new ProjectInputs(cwd).verify({...checked.sources, [proof]: hash(unsaved)},
      file => file === path.join(cwd, proof) ? unsaved : undefined, new Set([proof]))
    assert.equal(overlay.get(proof)?.toString(), unsaved)
    assert.equal(overlay.size, 1)
    assert.equal(decision(approvals, cwd, rule), 'approved')
    assert.equal(decision(approvals, tmp, rule), 'new')
    const text = statementText(approvals, state, 3)
    for (const word of ['Statement review · approved', 'a: u32', 'FK::under', 'x86_64-linux', 'bridge/Spec.antt', 'bridge/Proof.antt'])
      assert(text.includes(word), word)
    const sent = exportDecisions(approvals, state, file)
    assert(!sent.includes(cwd))
    assert.doesNotMatch(sent, /"sources"|pub proof_pair|requires x < 255/)
    assert.equal(exportDecisions(approvals, editedProof, file), sent)
    assert.equal(JSON.parse(sent).rules.length, 1)
    // A prior export stays on disk. Its contents confer no local approval.
    const other = new Approvals({get: key => old.get(key), update: (key, v) => v ? old.set(key, v) : old.delete(key)}, 'other')
    const safety = selection.statements[0]
    assert(safety.digest)
    other.approve(manifest, safety.name, {digest: safety.digest, contract: safety.contract}, {files: {}})
    const part = {root: cwd, report: selection}
    const updated = exportDecisions(other, part, file, sent)
    assert.deepEqual(JSON.parse(updated).rules.map((r: {function: string}) => r.function), ['pair_is_under', 'pair_safe'])
    assert.equal(decision(other, cwd, rule), 'new')
    assert.equal(JSON.parse(exportDecisions(other, part, file)).rules.length, 1)
    const duplicate = JSON.parse(sent)
    duplicate.rules.push(duplicate.rules[0])
    for (const invalid of [sent.replace('rox.toml', 'other/rox.toml'), sent.replace('unirox', 'rox'), JSON.stringify(duplicate)]) {
      assert.throws(() => exportDecisions(other, part, file, invalid), /valid approval/)
      assert.throws(() => fromExport(cwd, file, invalid, rule), /valid approval/)
    }
    await fs.writeFile(file, updated)
    const both = await run({...program, args: ['check', '.', '--claim', rule.name, '--claim', safety.name, '--require-reviewed', file, '--json'],
      env: {...program.env, ROX_RAT: rat}}, '', jobs.begin())
    assert.equal(both.status, 0, both.out + both.err)
    assert.equal(JSON.parse(both.out).review.approved, 2)
    await fs.writeFile(file, sent)
    const audit = await run({...program, args: ['check', '.', '--claim', rule.name, '--require-reviewed', file, '--json'],
      env: {...program.env, ROX_RAT: rat}}, '', jobs.begin())
    assert.equal(audit.status, 0, audit.out + audit.err)
    assert.equal(JSON.parse(audit.out).review.approved, 1)
    const tampered = structuredClone(checked)
    tampered.statements[3].contract.given.push('changed')
    assert.throws(() => readProject({...direct, out: JSON.stringify(tampered)}, 'check', []))
    for (const change of ['assumption', 'weaker', 'target']) {
      const other = {...program, env: {...program.env, ROX_TEST_CASE: change}}
      const report = readProject(await requestProject(other, rat, 'check', [], [], jobs.begin()), 'check', [])
      assert.equal(decision(approvals, cwd, report.statements[3]), 'changed', change)
      assert.match(statementText(approvals, {root: cwd, report}, 3), /Previously approved statement/)
      const diff = fromExport(cwd, file, sent, report.statements[3])
      const value = change === 'assumption' ? 'a = 0' : change === 'weaker' ? 'result fits in 64 bits' : 'aarch64-macos'
      assert(!diff.before.includes(value) && diff.after.includes(value), change)
      assert(diff.before.includes('bridge/Spec.antt') && diff.before.includes('x86_64-linux'))
      assert.throws(() => exportDecisions(approvals, {root: cwd, report}, file))
    }
    await requestProject(program, rat, 'check', [], [], jobs.begin())
    const stale = await requestProject(program, rat, 'replay', [], buffers, jobs.begin())
    assert.equal(stale.status, 2)
    assert.throws(() => readProject(stale, 'replay', []), /bridge\/under.cpp/)
    const changed = readProject(await requestProject(program, rat, 'check', [], buffers, jobs.begin()), 'check', [])
    assert.equal(changed.exit, 1)
    assert.equal(changed.sources['bridge/under.cpp'], hash(edited))
    const view = details(changed)
    assert.equal(decision(approvals, cwd, changed.statements[3]), 'approved')
    assert.match(statementText(approvals, {root: cwd, report: changed}, 3), /Proof · refuted[\s\S]*Statement review · approved/)
    approvals.forget(manifest, rule.name)
    assert.equal(decision(approvals, cwd, rule), 'new')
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
    const half = {...program, cwd: path.join(tmp, 'half')}
    await fs.cp(path.join(repo, 'rox/tests/unirox/rust'), half.cwd, {recursive: true})
    const source = path.join(half.cwd, 'src/lib.rs')
    const start = await fs.readFile(source, 'utf8')
    const panic = [{fileName: source, text: start.replace('n / 2', 'n / n')}]
    const safe = readProject(await requestProject(half, rat, 'check', [], [], jobs.begin()), 'check', [])
    assert.equal(safe.coverage.proved, 1)
    const open = readProject(await requestProject(half, rat, 'check', [], panic, jobs.begin()), 'check', [])
    const questions = details(open)
    assert.equal(open.exit, 1)
    assert.equal(questions.rows[0].verdict, 'open')
    assert.match(questions.rows[0].description, /n == 0/)
    assert(questions.lines.includes('safe · proved'))
    assert(questions.lines.includes('never panics · open'))
    assert.match(statementText(approvals, {root: half.cwd, report: open}, 0), /safe · proved\nnever panics · open/)
    const checkedAgain = readProject(await requestProject(half, rat, 'replay', [], panic, jobs.begin()), 'replay', [])
    assert.deepEqual(checkedAgain.verdicts, open.verdicts)
    assert.equal(await fs.readFile(source, 'utf8'), start)
    const canceled = jobs.begin()
    jobs.invalidate()
    await assert.rejects(requestProject(program, rat, 'check', [], buffers, canceled), {name: 'AbortError'})
  })
