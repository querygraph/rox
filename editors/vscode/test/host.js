'use strict'

// Runs inside VS Code, against the packaged extension and real Rattle. test_host.py starts it.
const assert = require('node:assert/strict')
const path = require('node:path')
const fs = require('node:fs/promises')
const vscode = require('vscode')

const execute = (...args) => vscode.commands.executeCommand(...args)

async function until(action, message) {
  for (let i = 0; i < 100; i++) {
    const value = await action()
    if (value) return value
    await new Promise(resolve => setTimeout(resolve, 100))
  }
  assert.fail(message)
}

const CODE = `pub struct Tank { pub level: u32, pub limit: u32 }

//@ panics only when tank.limit < tank.level
pub fn room(tank: &Tank) -> u32 {
    tank.limit - tank.level
}

// é😀
pub fn careless(a: u32, b: u32) -> u32 { a + b }
`

async function run() {
  const folder = vscode.workspace.workspaceFolders[0].uri.fsPath, file = path.join(folder, 'tank.rs')
  await fs.writeFile(file, CODE)
  const doc = await vscode.workspace.openTextDocument(file)
  await vscode.window.showTextDocument(doc)
  await vscode.extensions.getExtension('querygraph.rox').activate()
  const lenses = () => execute('vscode.executeCodeLensProvider', doc.uri, 20)
  const link = async id => until(async () => (await lenses()).find(l => l.command?.arguments?.[2] === id)?.command, 'no link for ' + id)
  const check = async id => { const c = await link(id); return execute(c.command, ...c.arguments) }
  const problems = () => vscode.languages.getDiagnostics(doc.uri).filter(d => d.source === 'Rox')
  const replace = async (from, to) => {
    const at = doc.getText().indexOf(from), change = new vscode.WorkspaceEdit()
    assert(at >= 0, from)
    change.replace(doc.uri, new vscode.Range(doc.positionAt(at), doc.positionAt(at + from.length)), to)
    assert(await vscode.workspace.applyEdit(change))
  }

  // One check gives each function its verdict, and the reason at its line.
  const first = await check('room')
  assert.deepEqual([first.verdict, first.sentence, first.rule], ['proved', 'safe, panics only when tank.limit < tank.level', 'new'], JSON.stringify(first))
  assert.match((await link('careless')).title, /safe, may panic/)
  assert.deepEqual(problems().map(p => [p.range.start.line, p.severity]), [[8, vscode.DiagnosticSeverity.Warning]])
  assert.match(problems()[0].message, /addition may overflow, when `a \+ b` doesn't fit in `u32`/)

  // An approval survives a new body, in text that isn't saved.
  assert.match(await execute('rox.approveRule'), /^[0-9a-f]{64}$/)
  await replace('tank.limit - tank.level', 'let limit = tank.limit;\n    limit - tank.level')
  assert(doc.isDirty)
  await until(async () => /Verify room/.test((await link('room')).title), 'a stale verdict stayed')
  assert.equal(problems().length, 0)
  const second = await check('room')
  assert.deepEqual([second.verdict, second.rule], ['proved', 'approved'], JSON.stringify(second))
  assert.equal(await fs.readFile(file, 'utf8'), CODE, 'the file on disk changed')

  // What it exports, Rox can check on any machine.
  const target = vscode.Uri.file(path.join(folder, 'rox-approvals.json'))
  await execute('rox.exportApprovals', target)
  const {rules} = JSON.parse(await fs.readFile(target.fsPath, 'utf8'))
  assert.deepEqual(rules.map(r => [r.file, r.function, r.digest]), [['tank.rs', 'room', second.digest]])

  // A weaker rule is still proved, and a person has to read it again.
  await replace('tank.limit < tank.level', 'tank.limit <= tank.level')
  const third = await check('room')
  assert.deepEqual([third.verdict, third.rule], ['proved', 'changed'], JSON.stringify(third))
  assert.match(third.title, /\$\(warning\) Rox: room · approved rule changed/)
  assert.match((await link('room')).title, /approved rule changed/)
  assert(problems().some(p => p.code === 'approval' && p.range.start.line === 3), 'no problem at the function')
  const change = await execute('rox.compareRule', 'tank.rs')
  assert(change.before.includes('limit < tank') && change.after.includes('limit <= tank'))
  await vscode.window.showTextDocument(doc)

  // A wrong rule isn't proved.
  await replace('tank.limit <= tank.level', 'tank.limit == 7')
  const wrong = await check('room')
  assert.deepEqual([wrong.verdict, wrong.sentence], ['open', 'safe, but a rule isn\'t proved'], JSON.stringify(wrong))

  // Cancelling leaves nothing behind, and the next check still works.
  await replace('a + b', 'a - b')
  const pending = check('careless')
  await until(async () => (await lenses()).some(l => /Checking/.test(l.command?.title)), 'the check did not start')
  await execute('rox.cancel')
  assert.equal(await pending, undefined)
  const last = await check('careless')
  assert.equal(last.verdict, 'partial', JSON.stringify(last))
  assert.match(problems().map(p => p.message).join(), /subtraction may go below zero, when `a < b`/)

  // Only when asked, Rox runs the code to show a panic.
  await vscode.workspace.getConfiguration('rox').update('examples', true, vscode.ConfigurationTarget.Global)
  const shown = await until(async () => { const r = await check('careless'); return r?.verdict === 'partial' && r }, 'no verdict with examples')
  assert.equal(shown.sentence, 'safe, panics on `careless(0, 1)`')
  await fs.writeFile(path.join(folder, 'success'), '')
}

module.exports = {run}
