// Runs inside VS Code, against the packaged extension. A script answers in place of Blood, with what Blood 0.0.24 once said
// about the package `pages` of Box's tests. try.ts starts it.
import assert from 'node:assert/strict'
import {spawnSync} from 'node:child_process'
import fs from 'node:fs/promises'
import path from 'node:path'
import * as vscode from 'vscode'

const execute = (command: string, ...args: unknown[]): Thenable<any> => vscode.commands.executeCommand(command, ...args)

async function until<T>(action: () => T | Promise<T>, message: string) {
  for (let i = 0; i < 100; i++) {
    const value = await action()
    if (value) return value as Exclude<T, undefined | false>
    await new Promise(resolve => setTimeout(resolve, 100))
  }
  throw new assert.AssertionError({message})
}

export async function run() {
  const workspace = vscode.workspace.workspaceFolders![0].uri.fsPath, tests = process.env.BOX_TESTS
  assert(tests, 'try.ts names the folder of Box\'s tests')
  const sample = path.join(tests, 'samples/pages'), folder = path.join(workspace, 'pages'), file = path.join(folder, 'pages.blood')
  await fs.mkdir(folder)
  for (const name of ['package.blood', 'pages.blood', 'pages_tests.blood']) await fs.copyFile(path.join(sample, name), path.join(folder, name))
  // The script reads these two. The setting names the script, as it would name Blood.
  const version = path.join(tests, 'samples/blood-0.0.24.txt'), blood = path.join(tests, 'kept-blood.sh')
  Object.assign(process.env, {KEPT: path.join(sample, 'answers/0.0.24'), KEPT_VERSION: version})
  await vscode.workspace.getConfiguration('box').update('blood', blood, vscode.ConfigurationTarget.Global)
  const doc = await vscode.workspace.openTextDocument(file)
  await vscode.window.showTextDocument(doc)
  const extension = vscode.extensions.getExtension('querygraph.box')!
  await extension.activate()
  const lenses = (): Thenable<vscode.CodeLens[]> => execute('vscode.executeCodeLensProvider', doc.uri, 20)
  const link = async (id: string) => until(async () => (await lenses()).find(l => l.command?.arguments?.[2] === id)?.command, 'no link for ' + id)
  const check = async (id: string) => { const c = await link(id); return execute(c.command, ...c.arguments!) }
  const problems = () => vscode.languages.getDiagnostics(doc.uri).filter(d => d.source === 'Box')
  const replace = async (from: string, to: string) => {
    const at = doc.getText().indexOf(from), change = new vscode.WorkspaceEdit()
    assert(at >= 0, from)
    change.replace(doc.uri, new vscode.Range(doc.positionAt(at), doc.positionAt(at + from.length)), to)
    assert(await vscode.workspace.applyEdit(change))
  }
  const stale = () => until(async () => /Verify count/.test((await link('pages.count')).title), 'a stale verdict stayed')

  // One check gives each function its verdict, and marks each check that stays in the program at its line.
  const first = await check('pages.count')
  assert.deepEqual([first.verdict, first.sentence, first.rule], ['partial', 'Blood proved 3 of 4 checks in advance, and 1 can stop the program', 'new'], JSON.stringify(first))
  assert.match((await link('pages.first')).title, /Blood didn't prove its 1 check, which can stop the program/)
  assert.match((await link('pages.sheets')).title, /Blood lists no check in it/)
  const warning = vscode.DiagnosticSeverity.Warning
  assert.deepEqual(problems().map(p => [p.range.start.line, p.severity]), [[8, warning], [12, warning], [14, warning]])
  assert.match(problems()[0].message, /^pages\.count: Blood didn't prove that the check of an addition at line 9, column 42 can't fail\./)

  // A person approves the contract: the head of the function, its `requires` and its `ensures`.
  assert.match(await execute('box.approveRule'), /^[0-9a-f]{64}$/)

  // Blood reads the disk. So text that isn't saved gets no verdict, and the file isn't saved for the person.
  await replace('whole + 1', '1 + whole')
  assert(doc.isDirty)
  await stale()
  assert.equal(problems().length, 0)
  const unsaved = await check('pages.count')
  assert.equal(unsaved.verdict, 'unknown', JSON.stringify(unsaved))
  assert.match(unsaved.message, /Save the package's files first/)
  assert(doc.isDirty, 'the check saved the file')

  // The approval survives a new body.
  assert(await doc.save())
  const second = await check('pages.count')
  assert.deepEqual([second.verdict, second.rule], ['partial', 'approved'], JSON.stringify(second))

  // What the editor exports, Box holds a build to, on any machine.
  const target = vscode.Uri.file(path.join(workspace, 'box-approvals.json'))
  await execute('box.exportApprovals', target)
  const {tool, rules} = JSON.parse(await fs.readFile(target.fsPath, 'utf8'))
  assert.deepEqual([tool, rules.map((r: any) => [r.file, r.function, r.digest])], ['box', [['pages/pages.blood', 'pages.count', second.digest]]])
  const box = path.join(extension.extensionPath, 'tool/bin/box')
  const build = (command: string) => spawnSync(box, [command, folder, '--approved', target.fsPath], {encoding: 'utf8', env: {...process.env, BOX_BLOOD: blood}})
  const held = build('contracts')
  assert.deepEqual([held.status, held.stderr], [0, ''], held.stdout)
  assert.match(held.stdout, /^The contract of `pages\.count` in pages\/pages\.blood is the one that was approved\.$/m)

  // Whoever takes an `ensures` out takes a check out of the program. The editor says so, and so does the build.
  await replace('ensures { n => n >= rows / size }', '// nothing is promised')
  assert(await doc.save())
  const third = await check('pages.count')
  assert.deepEqual([third.verdict, third.rule], ['partial', 'changed'], JSON.stringify(third))
  assert.match(third.title, /\$\(warning\) Box: count · approved rule changed/)
  assert.match((await link('pages.count')).title, /approved rule changed/)
  for (const command of ['contracts', 'check']) {
    const broken = build(command)
    assert.equal(broken.status, 1, command + ': ' + broken.stderr)
    assert.match(broken.stdout, /^The contract of `pages\.count` in pages\/pages\.blood isn't the one that was approved\.$/m)
  }

  // A new person's way in: the setup, and the whole file at once.
  const ready = await execute('box.checkSetup')
  assert.equal(ready.ready, true, JSON.stringify(ready))
  assert.deepEqual(ready.rows.map((row: any) => row.label), ['box 0.1.0', 'blood 0.0.24 (store vintage #e480e909), which is a version that this Box was tried with'])
  await vscode.window.showTextDocument(doc)
  const whole = await execute('box.verifyFile')
  assert.deepEqual(whole.functions, {'pages.count': 'partial', 'pages.first': 'open', 'pages.twice': 'open', 'pages.sheets': 'partial'}, JSON.stringify(whole))
  assert.equal(whole.title, '$(circle-slash) Box: pages.blood · 0 of 4 proved')

  // A verdict goes stale with another file of the package, as one that Blood reads too.
  await fs.appendFile(path.join(folder, 'pages_tests.blood'), '\n// more\n')
  await stale()

  // Box reads no answer from a Blood that it wasn't tried with.
  const newer = path.join(workspace, 'version.txt')
  await fs.writeFile(newer, 'blood 0.0.27 (store vintage #1)\n')
  process.env.KEPT_VERSION = newer
  const untried = await check('pages.count')
  assert.deepEqual([untried.verdict, untried.sentence], ['unknown', 'Blood is of a version that this Box wasn\'t tried with'], JSON.stringify(untried))
  const unready = await execute('box.checkSetup')
  assert.equal(unready.ready, false, JSON.stringify(unready))
  assert.match(unready.message, /says `blood 0\.0\.27 \(store vintage #1\)`, and this Box was tried with Blood 0\.0\.24, 0\.0\.25, 0\.0\.26, 0\.0\.28 and 0\.0\.29/)
  process.env.KEPT_VERSION = version

  // A Blood file in no package has nothing to verify, and Box says why.
  const alone = path.join(workspace, 'alone.blood')
  await fs.writeFile(alone, 'fn one() -> u64 { 1 }\n')
  await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(alone))
  const lost = await execute('box.verifyFile')
  assert.equal(lost.verdict, 'unknown', JSON.stringify(lost))
  assert.match(lost.message, /is in no folder with a package\.blood, so it belongs to no Blood package\./)
  await fs.writeFile(path.join(workspace, 'success'), '')
}
