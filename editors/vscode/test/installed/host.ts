// A second extension is the test driver. Rox itself is an installed production extension.
import assert from 'node:assert/strict'
import {spawnSync} from 'node:child_process'
import fs from 'node:fs/promises'
import os from 'node:os'
import path from 'node:path'
import * as vscode from 'vscode'

const execute = (command: string, ...args: unknown[]): Thenable<any> => vscode.commands.executeCommand(command, ...args)
async function until<T>(get: () => Promise<T>, why: string): Promise<NonNullable<T>> {
  for (let i = 0; i < 120; i++) {
    const value = await get()
    if (value) return value
    await new Promise(done => setTimeout(done, 125))
  }
  throw Error(why)
}

// Run against an installed candidate or the local extension under development.
// The client-only test uses an explicitly selected Rat double outside the extension.
async function projectClaims(folder: string) {
  const commands = new Set(await vscode.commands.getCommands(true))
  for (const action of ['checkProject', 'proveProject', 'replayProject', 'selectClaims', 'showProjectEvidence'])
    assert(commands.has('rox.' + action), action)
  if (process.env.ROX_TEST_RAT) {
    assert(path.isAbsolute(process.env.ROX_TEST_RAT))
    await vscode.workspace.getConfiguration('rox').update('ratExecutable', process.env.ROX_TEST_RAT, vscode.ConfigurationTarget.Global)
  }
  const cpp = await vscode.workspace.openTextDocument(path.join(folder, 'bridge/under.cpp'))
  const blood = vscode.Uri.file(path.join(folder, 'words/words.blood'))
  const text = cpp.getText()
  const at = text.indexOf('<< 32')
  assert(at >= 0)
  await vscode.window.showTextDocument(cpp, {preview: false})
  const marks = () => vscode.languages.getDiagnostics(blood).filter(d => d.source === 'Rox' && d.code === 'pair_is_under')
  const expect = async (op: string, exit: number) => {
    const report = await execute('rox.' + op + 'Project')
    assert.equal(report?.format, 'rox-claims-1', op + ' did not return a project report')
    assert.equal(report.exit, exit)
    assert.deepEqual(report.run.selection, ['pair_checks', 'pair_safe', 'pair_post', 'pair_is_under'])
    assert.deepEqual(report.evidence.claims.map((c: {verdict: string}) => c.verdict),
      ['proved', 'proved', 'proved', exit === 0 ? 'proved' : 'refuted'])
    return report
  }
  if (process.env.ROX_TEST_PASS === 'reopen') {
    await expect('replay', 0)
    assert.equal(marks().length, 0)
  } else {
    const original = await expect('check', 0)
    const change = new vscode.WorkspaceEdit()
    change.replace(cpp.uri, new vscode.Range(cpp.positionAt(at), cpp.positionAt(at + 5)), '<< 31')
    assert(await vscode.workspace.applyEdit(change))
    assert(cpp.isDirty)
    assert.equal(await execute('rox.replayProject'), undefined, 'stale replay supplied an answer')
    const broken = await expect('check', 1)
    assert.equal(await fs.readFile(cpp.fileName, 'utf8'), text)
    const error = await until(async () => marks()[0], 'missing diagnostic for the refuted equality')
    assert.equal(error.range.start.line, broken.evidence.claims[3].source.line - 1)
    assert.equal(error.severity, vscode.DiagnosticSeverity.Error)
    assert.match(error.message, /4294967296.*2147483648/)
    const replay = await expect('replay', 1)
    assert.deepEqual(replay.verdicts, broken.verdicts)
    await execute('rox.showProjectEvidence')
    assert.deepEqual(JSON.parse(vscode.window.activeTextEditor!.document.getText()), replay)
    await vscode.window.showTextDocument(cpp, {preview: false})
    await execute('workbench.action.files.revert')
    await until(async () => !cpp.isDirty && marks().length === 0, 'the old diagnostic survived a repair')
    assert.equal(cpp.getText(), text)
    assert.deepEqual((await expect('prove', 0)).verdicts, original.verdicts)
    assert.deepEqual((await expect('replay', 0)).verdicts, original.verdicts)
  }
  await fs.writeFile(process.env.ROX_TEST_RECEIPT!, 'Project commands passed')
}

export async function run() {
  const folder = vscode.workspace.workspaceFolders![0].uri.fsPath
  const ext = vscode.extensions.getExtension('querygraph.rox')
  assert(ext && vscode.workspace.isTrusted)
  const sibling = !!vscode.extensions.getExtension('querygraph.vox')
  const activated = await ext.activate()
  if (process.env.ROX_TEST_PROJECT) return projectClaims(folder)
  const {failed} = activated
  assert.deepEqual(failed, sibling ? ['vox'] : [])
  const commands = new Set(await vscode.commands.getCommands(true))
  for (const key of ['rox.verifyFunction', 'rox.continuousProving', 'box.verifyFunction', 'rat.check', 'rox.verifyRattle',
    'lox.verifyFunction', 'lox.verifyFile', 'lox.openProof', 'lox.replayProof', 'box.proveContract', 'box.tryBridge', 'box.replayProof'])
    assert(commands.has(key), key)
  const open = async (name: string, text: string) => {
    const file = path.join(folder, name)
    await fs.writeFile(file, text)
    const doc = await vscode.workspace.openTextDocument(file)
    await vscode.window.showTextDocument(doc, {preview: false})
    return doc
  }
  const verify = async (doc: vscode.TextDocument, tool: string, id: string) => {
    const link = await until(async () => {
      const links: vscode.CodeLens[] = await execute('vscode.executeCodeLensProvider', doc.uri, 32)
      const checks = links.filter(l => l.command?.command.endsWith('.verifyFunction'))
      assert(checks.every(l => l.command?.command === tool + '.verifyFunction'))
      return checks.find(l => l.command?.arguments?.[2] === id)?.command
    }, 'No Verify link for ' + id)
    return execute(link.command, ...link.arguments!)
  }
  if (process.env.ROX_TEST_PASS === 'reopen') {
    const doc = await vscode.workspace.openTextDocument(path.join(folder, 'pages.blood'))
    await vscode.window.showTextDocument(doc, {preview: false})
    const result = await verify(doc, 'box', 'pages.count')
    assert.deepEqual([result?.verdict, result?.rule], ['partial', 'approved'], JSON.stringify(result))
    await fs.writeFile(path.join(folder, 'success'), 'Reopened')
    return
  }
  const rs = await open('half.rs', 'pub fn half(n: u32) -> u32 { n / 2 }\n')
  const lenses: vscode.CodeLens[] = await execute('vscode.executeCodeLensProvider', rs.uri, 20)
  assert(lenses.some(l => l.command?.command === 'rox.verifyFunction'))
  // Run with a second extension carrying Vox's old ID to confirm that only Vox yields.
  if (!sibling) {
    assert(commands.has('vox.openProof'))
    assert(commands.has('vox.openTypeSecPolicy'))
  }
  const blood = process.env.BOX_LIVE_BLOOD
  if (blood && !sibling) {
    assert(path.isAbsolute(blood))
    await vscode.workspace.getConfiguration('box').update('blood', blood, vscode.ConfigurationTarget.Global)
    const ready = await execute('box.checkSetup')
    assert.equal(ready.ready, true, ready.message)
    assert.match(ready.rows[1].label, /blood 0\.0\.25 /)
    await open('package.blood', 'Package {\n    name: "pages"\n    version: "0.1.0"\n    caps: []\n}\n')
    const text = 'namespace pages\n\npub fn count(rows: u64, size: u64) -> u64\n    requires size > 0\n    ensures { n => n >= rows / size }\n{\n    let whole = rows / size\n    if rows % size == 0 { whole } else { whole + 1 }\n}\n'
    const doc = await open('pages.blood', text)
    const result = await verify(doc, 'box', 'pages.count')
    assert.deepEqual([result?.verdict, result?.rule], ['partial', 'new'], JSON.stringify(result))
    assert.match(result.sentence, /3 of 4 checks/)
    const site = await until(async () => vscode.languages.getDiagnostics(doc.uri).find(d => d.source === 'Box'), 'No runtime warning')
    assert.equal(site.range.start.line, 7)
    const digest = await execute('box.approveRule')
    assert.match(digest, /^[a-f0-9]{64}$/)
    const file = vscode.Uri.file(path.join(folder, 'approved.json'))
    await execute('box.exportApprovals', file)
    assert.equal(JSON.parse(await fs.readFile(file.fsPath, 'utf8')).rules[0].digest, digest)
    // An agent can use the exported decision verbatim, including after the project moves.
    const project = await fs.mkdtemp(path.join(os.tmpdir(), 'Box review '))
    try {
      for (const name of ['package.blood', 'pages.blood', 'approved.json'])
        await fs.copyFile(path.join(folder, name), path.join(project, name))
      const cli = path.join(ext.extensionPath, 'box/tool/bin/box')
      const review = (expected: number) => {
        const result = spawnSync(cli, ['contracts', '.', '--require-reviewed', 'approved.json', '--json'],
          {cwd: project, encoding: 'utf8', timeout: 15_000, env: {...process.env, BOX_BLOOD: path.join(project, 'absent')}})
        assert.equal(result.status, expected, result.stderr)
        const report = JSON.parse(result.stdout)
        assert.equal(report.format, 'box-contracts-1')
        assert.equal(report.proof, false)
        assert.equal(report.review.passed, expected === 0)
        return report
      }
      assert.equal(review(0).functions[0].promise.digest, digest)
      await fs.writeFile(path.join(project, 'pages.blood'), text.replace('requires size > 0', 'requires size > 1'))
      assert.equal(review(1).approvals[0].standing, 'changed')
    } finally { await fs.rm(project, {recursive: true, force: true}) }
    await execute('box.forgetRule')
    await verify(doc, 'box', 'pages.count')
    // A production caller cannot approve a matching contract by passing the test-only argument.
    let ended = false
    const approval = execute('box.importApprovals', file, ['pages.count']).then(result => { ended = true; return result })
    await until(async () => { await execute('workbench.action.closeQuickOpen'); return ended }, 'Review picker stayed open')
    assert.equal(await approval, undefined)
    assert.equal((await verify(doc, 'box', 'pages.count')).rule, 'new')
    assert.equal(await execute('box.approveRule'), digest)
    assert.equal(await fs.readFile(doc.fileName, 'utf8'), text)
    console.log('Verified a live Blood package, its runtime warning and approval boundary.')
  }
  await fs.writeFile(path.join(folder, 'success'), 'OK')
}
