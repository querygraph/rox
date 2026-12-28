// Box's smaller test, for an extension that Box shares with other tools. Whoever builds that extension runs it, inside
// VS Code. It needs no Blood: the links above a file's functions come from the adapter and from `box` alone. The tests
// with Blood's kept answers are in ../host.ts.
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
  const folder = path.join(vscode.workspace.workspaceFolders![0].uri.fsPath, 'small'), file = path.join(folder, 'small.blood')
  await fs.mkdir(folder)
  await fs.writeFile(path.join(folder, 'package.blood'), 'Package {\n    name: "small"\n    version: "0.1.0"\n    caps: []\n}\n')
  await fs.writeFile(file, 'namespace small\n\npub fn half(n: u64) -> u64 { n / 2 }\n\nfn twice(n: u64) -> u64 { n + n }\n')
  const doc = await vscode.workspace.openTextDocument(file)
  await vscode.window.showTextDocument(doc)
  // The extension that holds Box, whatever it is called.
  const holder = vscode.extensions.all.find(each => each.packageJSON.contributes?.commands?.some((c: {command: string}) => c.command === 'box.verifyFunction'))
  assert.ok(holder, 'no extension has Box')
  const started = await holder.activate()
  assert.ok(!started?.failed?.includes('box'), 'Box could not start')
  // The program lists the functions. So it is there, in Box's own folder, and it runs on this machine.
  const links = (): Thenable<vscode.CodeLens[]> => execute('vscode.executeCodeLensProvider', doc.uri, 20)
  const link = (id: string) => until(async () => (await links()).find(l => l.command?.arguments?.[2] === id)?.command, 'no link for ' + id)
  for (const id of ['small.half', 'small.twice']) assert.equal((await link(id)).command, 'box.verifyFunction')
  await fs.writeFile(path.join(folder, '..', 'success'), '')
}
