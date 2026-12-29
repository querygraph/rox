// Exercise the packaged extension in a disposable VS Code profile with real compilers.
// Run this suite with the combined build. No project files or workspace settings are needed.
import assert from 'node:assert/strict'
import fs from 'node:fs/promises'
import path from 'node:path'
import * as vscode from 'vscode'

const runCommand = (name: string, ...args: unknown[]) => vscode.commands.executeCommand<any>(name, ...args)

// Revealing a result can move focus to the Explorer. Palette commands use
// the active editor, while the Verify link carries its own URI.
async function focus(editor: vscode.TextEditor) {
  const doc = editor.document
  const group = editor.viewColumn
  if (group === vscode.ViewColumn.One) await runCommand('workbench.action.focusFirstEditorGroup')
  if (group === vscode.ViewColumn.Two) await runCommand('workbench.action.focusSecondEditorGroup')
  await vscode.window.showTextDocument(doc, {viewColumn: group, preserveFocus: false})
  for (let i = 0; i < 50 && vscode.window.activeTextEditor?.document !== doc; i++)
    await new Promise(done => setTimeout(done, 50))
  assert.equal(vscode.window.activeTextEditor?.document.fileName, doc.fileName)
}

async function edit(editor: vscode.TextEditor, text: string) {
  const doc = editor.document
  const range = new vscode.Range(doc.positionAt(0), doc.positionAt(doc.getText().length))
  assert(await editor.edit(e => e.replace(range, text)))
  assert.equal(doc.getText(), text)
}

async function verify(editor: vscode.TextEditor, tool: string, id: string) {
  const doc = editor.document
  await vscode.window.showTextDocument(doc, editor.viewColumn)
  const command = tool + '.verifyFunction'
  const lenses = await vscode.commands.executeCommand<vscode.CodeLens[]>('vscode.executeCodeLensProvider', doc.uri, 40)
  const checks = lenses.map(l => l.command).filter(c => c?.command.endsWith('.verifyFunction'))
  assert(checks.every(c => c?.command === command), JSON.stringify(checks))
  const selected = checks.find(c => c?.arguments?.[2] === id)
  assert(selected?.arguments, 'Missing ' + command + ' for ' + id)
  return runCommand(command, ...selected.arguments)
}

async function checkCpp() {
  const filename = await runCommand('lox.openExample')
  const editor = vscode.window.activeTextEditor!
  const doc = editor.document
  assert.equal(doc.fileName, filename)
  const body = doc.getText()
  const check = () => verify(editor, 'lox', 'limit')
  const good = await check()
  if (process.env.ROX_TEST_CPP_HOLD === '1') {
    assert.equal(good?.verdict, 'unknown')
    assert.match(good.message, /pending the replacement Lox/)
    assert.equal(good.digest, undefined)
    return
  }
  assert.deepEqual([good?.verdict, good?.rule], ['proved', 'new'], JSON.stringify(good))
  assert.equal(await runCommand('lox.approveRule'), good.digest)
  assert.equal((await check()).rule, 'approved')
  const replay = await runCommand('lox.replayProof', 'limit')
  assert.equal(replay.functions[0].rule.digest, good.digest)
  assert.equal(replay.functions[0].verdict, 'proved')
  await focus(editor)
  await edit(editor, body.replace('return 100u;', 'return 99u;'))
  assert(doc.isDirty)
  const bad = await check()
  assert.equal(bad?.verdict, 'refuted', JSON.stringify(bad))
  assert.equal(bad.facts.example.inputs[0], 101)
  assert.equal(await fs.readFile(filename, 'utf8'), body)
  assert(vscode.languages.getDiagnostics(doc.uri).some(d => d.source === 'Lox' && d.message.includes('101')))
  await edit(editor, body.replaceAll('100u', '99u'))
  const changed = await check()
  assert.deepEqual([changed.verdict, changed.rule], ['proved', 'changed'])
  await edit(editor, body)
  assert.equal((await check()).rule, 'approved')
  await focus(editor)
  const version = doc.version
  const whole = await runCommand('lox.verifyFile')
  assert(whole?.functions, 'Missing whole-file result ' + JSON.stringify({whole, version, now: doc.version, closed: doc.isClosed,
    current: vscode.window.activeTextEditor?.document.fileName, dirty: doc.isDirty}))
  assert.equal(whole.functions.limit, 'proved')
  assert.equal(whole.functions.main, 'unknown')
  assert.match(await runCommand('lox.openProof', 'limit'), /Goal_subject/)
  assert(await doc.save())
  console.log('Lox showed the counterexample 101 and kept the original review separate.')
}

async function checkBridge() {
  const proved = await runCommand('box.tryBridge')
  assert.equal(proved?.id, 'words.pair', JSON.stringify(proved))
  assert.equal(proved.verdict, 'proved')
  assert(proved.questions.every((q: {verdict: string}) => q.verdict === 'proved'))
  const editor = vscode.window.visibleTextEditors.find(e => e.document.fileName.endsWith('words.blood'))!
  const doc = editor.document
  const text = doc.getText()
  const cpp = path.join(path.dirname(doc.fileName), '../bridge/under.cpp')
  const before = await fs.readFile(cpp, 'utf8')
  const view = vscode.window.visibleTextEditors.find(e => e.document.uri.scheme === 'box-evidence')
  assert(view?.document.getText().includes('boxproof.checked_exact_pair'))
  const replay = () => runCommand('box.replayProof')
  assert.equal((await replay()).replayed, true)
  assert.match(before, /<< 32/)
  await fs.writeFile(cpp, before.replace('<< 32', '<< 31'))
  try {
    await assert.rejects(async () => replay(), /input changed|stale/i)
  } finally {
    await fs.writeFile(cpp, before)
  }
  assert.equal((await replay()).verdict, 'proved')
  await vscode.window.showTextDocument(doc, editor.viewColumn)
  const site = await verify(editor, 'box', 'words.pair')
  assert.deepEqual([site.verdict, site.rule], ['partial', 'new'], JSON.stringify(site))
  await edit(editor, text.replace('<< 32', '<< 31'))
  await assert.rejects(async () => runCommand('box.proveContract'), /saved Blood file/)
  assert(await doc.save())
  const prove = async (name = 'pair') => {
    await focus(editor)
    const index = doc.getText().indexOf('fn ' + name + '(')
    assert.ok(index >= 0, 'Missing ' + name)
    const at = doc.positionAt(index)
    editor.selection = new vscode.Selection(at, at)
    return runCommand('box.proveContract')
  }
  const bad = await prove()
  assert.equal(bad?.verdict, 'refuted', JSON.stringify(bad))
  assert.match(bad.reasons[0].message, /a = 1, b = 0/)
  await edit(editor, text)
  assert(await doc.save())
  await assert.rejects(async () => replay(), /input changed|stale/i)
  assert.equal((await prove()).verdict, 'proved')
  assert.equal((await replay()).verdict, 'proved')
  assert.equal((await verify(editor, 'box', 'words.pair')).rule, 'new')
  console.log('Box proved the C++ agreement, refused stale inputs and reopened the edited Blood claim.')
  assert.equal((await prove('one_hot')).verdict, 'proved')
  await edit(editor, text.replace('requires n < 8', 'requires n <= 8'))
  assert(await doc.save())
  const boundary = await prove('one_hot')
  assert.equal(boundary.id, 'words.one_hot')
  assert.equal(boundary.questions[0].verdict, 'refuted')
  assert.match(boundary.reasons[0].message, /n = 8\)/)
  await edit(editor, text)
  assert(await doc.save())
  assert.equal((await prove('one_hot')).verdict, 'proved')
  assert.equal((await replay()).replayed, true)
  console.log('Box caught an out-of-bounds variable shift and replayed the repaired proof.')
}

export async function run() {
  const extension = vscode.extensions.getExtension('querygraph.rox')
  assert(extension && vscode.workspace.isTrusted)
  assert.deepEqual((await extension.activate()).failed, [])
  await checkCpp()
  await checkBridge()
  await fs.writeFile(path.join(vscode.workspace.workspaceFolders![0].uri.fsPath, 'success'), 'ok')
}
