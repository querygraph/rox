// The core in a real VS Code, with a language that needs no prover. ../../dev/try.ts starts it.
import assert from 'node:assert/strict'
import {writeFileSync} from 'node:fs'
import fs from 'node:fs/promises'
import path from 'node:path'
import * as vscode from 'vscode'
import {seen} from './adapter.ts'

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
  const folder = vscode.workspace.workspaceFolders![0].uri.fsPath, file = path.join(folder, 'a.toy')
  await fs.writeFile(file, '// é\nfirst = yes ; big\nsecond = yes ; small\nthird = no\n')
  const doc = await vscode.workspace.openTextDocument(file)
  await vscode.window.showTextDocument(doc)
  await vscode.extensions.getExtension('test.toy')!.activate()
  assert(seen.context?.subscriptions)
  const title = async (id: string): Promise<string> => (await execute('vscode.executeCodeLensProvider', doc.uri, 20)).find((l: vscode.CodeLens) => l.command?.arguments?.[2] === id)?.command.title
  const check = (id: string) => execute('toy.verifyFunction', doc.uri, doc.version, id)
  const problems = () => vscode.languages.getDiagnostics(doc.uri).filter(d => d.source === 'Toy').map(d => [d.range.start.line, d.code])
  const replace = async (from: string, to: string) => {
    const at = doc.getText().indexOf(from), change = new vscode.WorkspaceEdit()
    change.replace(doc.uri, new vscode.Range(doc.positionAt(at), doc.positionAt(at + from.length)), to)
    assert(at >= 0 && await vscode.workspace.applyEdit(change))
  }

  const first = await check('first')
  assert.deepEqual([first.verdict, first.rule, first.facts, first.problems, first.title], ['proved', 'new', {line: 2}, [], '$(verified-filled) Toy: first · yes'])
  assert.equal(await execute('toy.approveRule'), first.digest)

  // The system may report a write late, or a write of the same text. Neither makes a verdict stale, but a real change does.
  await fs.writeFile(file, doc.getText())
  await new Promise(resolve => setTimeout(resolve, 2000))
  assert.equal(await title('first'), '$(verified-filled) Toy: yes', 'a write of the same text dropped the verdict')
  await fs.writeFile(file, doc.getText() + 'fourth = yes\n')
  await until(async () => /Verify first/.test(await title('first')), 'a stale verdict stayed')
  // VS Code can miss a write, which isn't the core's doing. So ask it to read the file again.
  await execute('workbench.action.files.revert')
  await until(() => doc.getText().includes('fourth'), 'the editor did not read the file again')

  await check('second')
  await execute('toy.approveRule')
  assert.equal(await title('third'), '$(circle-slash) Toy: no')

  // Both approved rules change. The check of one function has to warn about both, though each is still proved.
  await replace('big', 'bigger')
  await replace('small', 'smaller')
  const changed = await check('first')
  assert.deepEqual([changed.verdict, changed.rule, changed.title], ['proved', 'changed', '$(warning) Toy: first · approved rule changed'])
  for (const id of ['first', 'second']) assert.equal(await title(id), '$(warning) Toy: approved rule changed')
  assert.deepEqual(problems(), [[1, 'approval'], [2, 'approval']])
  assert.equal(changed.problems.length, 2)

  // Approving one settles that one only.
  await execute('toy.approveRule')
  assert.equal(await title('first'), '$(verified-filled) Toy: yes')
  assert.deepEqual(problems(), [[2, 'approval']])

  // A failure that hides the rule is shown as itself. A proof whose rule can't be read isn't green, and neither is "gone".
  await replace('first = yes', 'first = no')
  const failed = await check('first')
  assert.deepEqual([failed.verdict, failed.rule, failed.title], ['open', 'unknown', '$(circle-slash) Toy: first · no'])
  await replace('first = no', 'first = lost')
  const lost = await check('first')
  assert.deepEqual([lost.verdict, lost.rule, lost.title], ['proved', 'unknown', '$(warning) Toy: first · approved rule not compared'])
  assert.deepEqual(problems().filter(p => p[0] === 1), [])
  await replace('first = lost', 'first = yes')
  assert.equal((await check('first')).rule, 'approved')

  // A rule that was approved and then deleted isn't quietly fine.
  await replace(' ; smaller', '')
  const removed = await check('second')
  assert.deepEqual([removed.verdict, removed.rule, removed.title], ['proved', 'removed', '$(warning) Toy: second · approved rule is gone'])
  const target = vscode.Uri.file(path.join(folder, 'toy-approvals.json'))
  await execute('toy.exportApprovals', target)
  const text = await fs.readFile(target.fsPath, 'utf8')
  assert(!text.includes(folder), 'an exported approval names a folder on this machine')
  assert.deepEqual(JSON.parse(text).rules.map((r: any) => [r.file, r.function, r.contract.rule]), [['a.toy', 'first', 'bigger'], ['a.toy', 'second', 'small']])
  // Editing that file approves nothing here.
  await fs.writeFile(target.fsPath, text.replaceAll(/"digest": "\w+"/g, '"digest": "' + first.digest + '"'))
  assert.equal((await check('second')).rule, 'removed')
  await execute('toy.forgetRule')
  assert.deepEqual(problems(), [])

  // A change right after the verdict, before the system watches the files, makes it stale too.
  for (const text of ['one', 'two', 'three', 'four']) {
    assert.equal((await until(async () => { const r = await check('first'); return r?.verdict === 'proved' && r }, 'no verdict')).rule, 'approved')
    writeFileSync(path.join(folder, 'toy.project'), text)
    await until(async () => /Verify first/.test(await title('first')), 'a stale verdict stayed after a quick change')
  }
  await fs.rm(path.join(folder, 'toy.project'))
  await until(async () => (await check('first'))?.verdict === 'proved', 'no verdict without the project file')

  await execute('toy.drop')
  assert.match(await title('first'), /Verify first/)

  // A project file that changed since the outline was read stops a check, and a visible change to it renews the outline.
  await title('first')
  await fs.writeFile(path.join(folder, 'toy.project'), 'one')
  const stale = await check('first')
  assert.deepEqual([stale.verdict, stale.message], ['unknown', 'The files changed. Verify again.'])
  assert.equal((await check('first')).verdict, 'proved', 'the next try used the old function list')
  const other = await vscode.workspace.openTextDocument(path.join(folder, 'toy.project'))
  const before = seen.outlines, change = new vscode.WorkspaceEdit()
  change.insert(other.uri, new vscode.Position(0, 0), 'x')
  assert(await vscode.workspace.applyEdit(change))
  assert(await other.save())
  await until(async () => (await check('first'))?.verdict === 'proved', 'the outline was not renewed')
  assert(seen.outlines > before)

  // A whole file has no one rule to approve. From its list, a person gets to each function.
  await fs.writeFile(path.join(folder, 'b.toy'), 'left = yes ; big\nright = no\n')
  const both = await vscode.workspace.openTextDocument(path.join(folder, 'b.toy'))
  await vscode.window.showTextDocument(both)
  const whole = await execute('toy.verifyFile')
  assert.deepEqual([whole.verdict, whole.functions, whole.title], ['open', {left: 'proved', right: 'open'}, '$(circle-slash) Toy: b.toy · 1 of 2 proved'])
  assert.equal(await execute('toy.approveRule'), undefined, 'a rule was approved that nobody saw')
  assert.equal(await execute('toy.showFunction', 'left'), '$(verified-filled) Toy: left · yes')
  assert.match(await execute('toy.approveRule'), /^[0-9a-f]{64}$/)
  assert.equal(await execute('toy.showFunction', 'none'), undefined)

  // A function that the check says nothing about keeps the file from looking proved.
  await fs.writeFile(path.join(folder, 'c.toy'), 'one = yes\ntwo = skip\n')
  await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(path.join(folder, 'c.toy')))
  const some = await execute('toy.verifyFile')
  assert.deepEqual([some.functions, some.title], [{one: 'proved', two: 'unknown'}, '$(question) Toy: c.toy · 1 of 2 proved'])
  assert.equal(await execute('toy.showFunction', 'two'), undefined)

  assert.equal((await execute('toy.checkSetup')).ready, true)
  const example = await execute('toy.openExample')
  assert.equal(await fs.readFile(example, 'utf8'), 'one = yes\n')
  await fs.writeFile(example, 'mine = yes\n')
  await execute('toy.openExample')
  assert.equal(await fs.readFile(example, 'utf8'), 'mine = yes\n', 'the example was written over')

  const closed = seen.disposed
  await vscode.workspace.getConfiguration('toy').update('loud', true, vscode.ConfigurationTarget.Global)
  await until(() => seen.disposed > closed, 'the adapter was not closed')
  assert.deepEqual(await execute('toy.checkSetup'), {ready: false, message: 'Too loud.'})
  await fs.writeFile(path.join(folder, 'success'), '')
}

