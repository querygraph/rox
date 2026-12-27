// Runs inside VS Code, against the packaged extension and real Rattle. try.ts starts it.
import assert from 'node:assert/strict'
import {execFileSync} from 'node:child_process'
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

const CODE = `pub struct Tank { pub level: u32, pub limit: u32 }

//@ panics only when tank.limit < tank.level
pub fn room(tank: &Tank) -> u32 {
    tank.limit - tank.level
}

// é😀
pub fn careless(a: u32, b: u32) -> u32 { a + b }
`

export async function run() {
  const folder = vscode.workspace.workspaceFolders![0].uri.fsPath, file = path.join(folder, 'tank.rs')
  await fs.writeFile(file, CODE)
  const doc = await vscode.workspace.openTextDocument(file)
  await vscode.window.showTextDocument(doc)
  await vscode.extensions.getExtension('querygraph.rox')!.activate()
  const lenses = (): Thenable<vscode.CodeLens[]> => execute('vscode.executeCodeLensProvider', doc.uri, 20)
  const link = async (id: string) => until(async () => (await lenses()).find(l => l.command?.arguments?.[2] === id)?.command, 'no link for ' + id)
  const check = async (id: string) => { const c = await link(id); return execute(c.command, ...c.arguments!) }
  const problems = () => vscode.languages.getDiagnostics(doc.uri).filter(d => d.source === 'Rox')
  const replace = async (from: string, to: string) => {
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
  assert.deepEqual(rules.map((r: any) => [r.file, r.function, r.digest]), [['tank.rs', 'room', second.digest]])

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
  // Rox answers at once about text that it has seen, so this text is new.
  await replace('a + b', 'a - b /* ' + Date.now() + ' */')
  const pending = check('careless')
  await until(async () => (await lenses()).some(l => /Checking/.test(l.command?.title ?? '')), 'the check did not start')
  await execute('rox.cancel')
  assert.equal(await pending, undefined)
  const last = await check('careless')
  assert.equal(last.verdict, 'partial', JSON.stringify(last))
  assert.match(problems().map(p => p.message).join(), /subtraction may go below zero, when `a < b`/)

  // A new person's way in: the setup, the example, and the whole file at once.
  const ready = await execute('rox.checkSetup')
  assert.equal(ready.ready, true, JSON.stringify(ready))
  assert.match(await execute('rox.openExample'), /tank\.rs$/)
  const whole = await execute('rox.verifyFile')
  assert.deepEqual(whole.functions, {room: 'proved', fill: 'proved', percent: 'partial'}, JSON.stringify(whole))
  assert.equal(whole.title, '$(warning) Rox: tank.rs · 2 of 3 proved')
  assert.match(await execute('rox.showFunction', 'percent'), /safe, may panic/)
  await vscode.window.showTextDocument(doc)

  // Only when asked, Rox runs the code to show a panic.
  await vscode.workspace.getConfiguration('rox').update('examples', true, vscode.ConfigurationTarget.Global)
  const shown = await until(async () => { const r = await check('careless'); return r?.verdict === 'partial' && r }, 'no verdict with examples')
  assert.equal(shown.sentence, 'safe, panics on `careless(0, 1)`')

  // A verdict on a crate that uses another also goes stale with the Cargo files and with that other crate.
  await vscode.workspace.getConfiguration('rox').update('examples', false, vscode.ConfigurationTarget.Global)
  for (const name of ['app', 'low']) await fs.mkdir(path.join(folder, name, 'src'), {recursive: true})
  const manifest = (name: string, more: string) => '[package]\nname = "' + name + '"\nversion = "0.1.0"\nedition = "2021"\n' + more
  const cargo = path.join(folder, 'app/Cargo.toml'), low = path.join(folder, 'low/src/lib.rs'), app = path.join(folder, 'app/src/lib.rs')
  await fs.writeFile(cargo, manifest('app', '[dependencies]\nlow = { path = "../low" }\n'))
  await fs.writeFile(path.join(folder, 'low/Cargo.toml'), manifest('low', ''))
  await fs.writeFile(low, 'pub fn half(a: u8) -> u8 { a / 2 }\n')
  const part = path.join(folder, 'app/src/part.rs')
  await fs.writeFile(part, 'pub fn third(a: u8) -> u8 { a / 3 }\n')
  await fs.writeFile(app, 'mod part;\npub fn quarter(a: u8) -> u8 { low::half(a) / 2 }\n')
  execFileSync('cargo', ['generate-lockfile', '--offline'], {cwd: path.join(folder, 'app')})
  const other = await vscode.workspace.openTextDocument(app)
  await vscode.window.showTextDocument(other)
  const title = async () => (await execute('vscode.executeCodeLensProvider', other.uri, 20))[0]?.command?.title || ''
  for (const [changed, text] of [[low, 'pub fn half(a: u8) -> u8 { a / 3 }\n'], [cargo, await fs.readFile(cargo, 'utf8') + '# more\n']]) {
    const answer = await until(async () => { const r = await execute('rox.verifyFunction', other.uri, other.version, 'quarter'); return r?.verdict !== 'unknown' && r }, 'no verdict with another crate')
    assert.equal(answer.sentence, 'safe, never panics')
    assert.match(await title(), /never panics/)
    await fs.writeFile(changed, text)
    await until(async () => /Verify quarter/.test(await title()), 'a stale verdict stayed after a change to ' + changed)
  }

  // Another file of the crate gains a module, while the file in the editor stays as it is. The editor's list of the
  // crate's files is then old. Rox says so before it proves anything, and the next try is about the new file too.
  const verify = () => execute('rox.verifyFunction', other.uri, other.version, 'quarter')
  const deep = path.join(folder, 'app/src/part/deep.rs')
  await fs.mkdir(path.dirname(deep))
  await fs.writeFile(deep, 'pub fn fifth(a: u8) -> u8 { a / 5 }\n')
  await fs.writeFile(part, 'pub mod deep;\npub fn third(a: u8) -> u8 { a / 3 }\n')
  const told = await verify()
  assert.deepEqual([told.verdict, told.message],
    ['unknown', 'Rox checked other files than the ones shown here: part/deep.rs is a file of the crate now. Verify again.'], JSON.stringify(told))
  const grown = await verify()
  assert.equal(grown.sentence, 'safe, never panics', JSON.stringify(grown))
  await fs.writeFile(deep, 'pub fn fifth(a: u8) -> u8 { a / 6 }\n')
  await until(async () => /Verify quarter/.test(await title()), 'a verdict stayed after a change to a file that the crate gained')

  // The same with a module that is only in another editor so far, in text that isn't saved. Nothing is saved for the person.
  await fs.writeFile(path.join(folder, 'app/src/part/more.rs'), 'pub fn sixth(a: u8) -> u8 { a / 6 }\n')
  const beside = await vscode.workspace.openTextDocument(part), add = new vscode.WorkspaceEdit()
  add.insert(beside.uri, new vscode.Position(0, 0), 'pub mod more;\n')
  assert(await vscode.workspace.applyEdit(add))
  assert.match((await verify()).message, /part\/more\.rs is a file of the crate now/)
  const unsaved = await verify()
  assert.equal(unsaved.sentence, 'safe, never panics', JSON.stringify(unsaved))
  assert(beside.isDirty, 'the other file was saved')
  assert(await beside.save())
  await fs.writeFile(path.join(folder, 'success'), '')
}

