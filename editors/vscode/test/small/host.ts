// Rox's smaller test, for an extension that Rox shares with other tools. Whoever builds that extension runs it, inside
// VS Code. It needs no prover: the links above a file's functions and the example come from the adapter and from `rox`
// alone. The tests with the prover are in ../host.ts.
import assert from 'node:assert/strict'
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
  const folder = vscode.workspace.workspaceFolders![0].uri.fsPath, file = path.join(folder, 'small.rs')
  await fs.writeFile(file, 'pub fn half(a: u8) -> u8 { a / 2 }\n\npub fn twice(a: u8) -> u8 { a * 2 }\n')
  const doc = await vscode.workspace.openTextDocument(file)
  await vscode.window.showTextDocument(doc)
  // The extension that holds Rox, whatever it is called.
  const holder = vscode.extensions.all.find(each => each.packageJSON.contributes?.commands?.some((c: {command: string}) => c.command === 'rox.verifyFunction'))
  assert.ok(holder, 'no extension has Rox')
  const started = await holder.activate()
  assert.ok(!started?.failed?.includes('rox'), 'Rox could not start')
  // The program lists the functions. So it is there, in Rox's own folder, and it runs on this machine.
  const links = (): Thenable<vscode.CodeLens[]> => execute('vscode.executeCodeLensProvider', doc.uri, 20)
  const link = (id: string) => until(async () => (await links()).find(l => l.command?.arguments?.[2] === id)?.command, 'no link for ' + id)
  for (const id of ['half', 'twice']) assert.equal((await link(id)).command, 'rox.verifyFunction')
  assert.match(await execute('rox.openExample'), /tank\.rs$/)
  await fs.writeFile(path.join(folder, 'success'), '')
}
