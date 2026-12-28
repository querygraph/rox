// Link a diagnostic only when this package's bytes match Rat's recorded source hash.
// The report itself remains a record of a saved run, even if a dependency changes.
import fs from 'node:fs/promises'
import path from 'node:path'
import type * as VSCode from 'vscode'
import {hash} from './core/text.ts'

export interface Place {file: string, line: number, message: string, goals?: {goal?: string}[]}
interface Package {inputs?: {source_sha256?: string}, result: string, places?: Place[]}

export async function packageFolder(root: string, file: string) {
  let folder = path.dirname(file)
  while (true) {
    const relative = path.relative(root, folder)
    if (path.isAbsolute(relative) || relative === '..' || relative.startsWith('..' + path.sep)) break
    if ((await fs.stat(path.join(folder, 'rat.toml')).catch(() => undefined))?.isFile()) return folder
    if (!relative) break
    folder = path.dirname(folder)
  }
  throw Error('No rat.toml in this workspace.')
}

// Rat pack::collect and pack::digest. A different packing rule simply disables links.
// Never follow a path supplied by a tool to decide what to read.
export async function snapshot(folder: string) {
  const files = new Map<string, string>()
  const lines = new Map<string, number>()
  let bytes = 0
  async function walk(prefix: string) {
    const directory = path.join(folder, prefix)
    for (const entry of await fs.readdir(directory, {withFileTypes: true})) {
      if (entry.name.startsWith('.')) continue
      const name = prefix + entry.name
      if (entry.isDirectory()) {
        if (prefix || ['src', 'specs', 'lemmas', 'proofs'].includes(name)) await walk(name + '/')
        continue
      }
      if (!prefix ? !(name === 'rat.toml' || /^(README|LICEN[CS]E|NOTICE|CHANGELOG)/.test(name))
          : !prefix.startsWith('src/') && !name.endsWith('.antt')) continue
      if (!entry.isFile() || !/^[a-zA-Z0-9_.+/-]+$/.test(name) || name.length >= 240 || name.split('/').some(part => part.startsWith('-')))
        throw Error('Unsupported Rat input.')
      const file = path.join(folder, name)
      bytes += (await fs.lstat(file)).size
      if (files.size >= 20_000 || bytes > 64 * 1024 * 1024) throw Error('Rat package is too large.')
      const data = await fs.readFile(file)
      files.set(name, hash(data))
      if (name.endsWith('.rt')) {
        let count = 1
        for (const byte of data) if (byte === 10) count++
        lines.set(name, count)
      }
    }
  }
  await walk('')
  if (!files.has('rat.toml')) throw Error('No saved package manifest.')
  const digest = hash([...files.keys()].sort().map(key => key + ' ' + files.get(key) + '\n').join(''))
  return {files, lines, digest}
}

type Saved = Awaited<ReturnType<typeof snapshot>>

export function problems(packages: Package[], saved: Saved) {
  const found = packages.filter(p => p.inputs?.source_sha256 === saved.digest)
  if (found.length !== 1 || found[0].result !== 'failed' || !Array.isArray(found[0].places)) return []
  return found[0].places.filter(p => p && saved.files.has(p.file) && p.file.endsWith('.rt') &&
    Number.isSafeInteger(p.line) && p.line > 0 && p.line <= (saved.lines.get(p.file) ?? 0) && typeof p.message === 'string')
}

// Only errors are attached to source. No buffer inherits a package proof.
export function diagnostics(vscode: typeof VSCode, context: VSCode.ExtensionContext) {
  const collection = vscode.languages.createDiagnosticCollection('rox-rattle')
  const watcher = vscode.workspace.createFileSystemWatcher('**/{rat.toml,rat.lock,*.rt,*.antt,src/**,README*,NOTICE*,LICEN?E*,CHANGELOG*}')
  let sequence = 0
  function clear() {
    sequence++
    collection.clear()
  }
  context.subscriptions.push(collection, watcher, watcher.onDidChange(clear), watcher.onDidCreate(clear),
    watcher.onDidDelete(clear), vscode.workspace.onDidChangeTextDocument(e => {
      if (e.contentChanges.length && e.document.uri.scheme === 'file') clear()
    }))
  return () => {
    clear()
    const mine = sequence
    return async (folder: string, packages: Package[]) => {
      if (mine !== sequence || !packages.some(p => p.result === 'failed')) return
      const saved = await snapshot(folder).catch(() => undefined)
      if (!saved || mine !== sequence) return
      const grouped = new Map<string, VSCode.Diagnostic[]>()
      for (const place of problems(packages, saved)) {
        const file = path.join(folder, place.file)
        const open = vscode.workspace.textDocuments.find(d => d.fileName === file)
        if (open && (open.isDirty || hash(open.getText()) !== saved.files.get(place.file))) continue
        const line = place.line - 1
        const goals = Array.isArray(place.goals) ? place.goals.map(g => g?.goal).filter(g => typeof g === 'string') : []
        const message = [place.message, ...goals].join('\n')
        const diagnostic = new vscode.Diagnostic(new vscode.Range(line, 0, line, 1), message, vscode.DiagnosticSeverity.Error)
        diagnostic.source = 'Rattle'
        const items = grouped.get(file) || []
        items.push(diagnostic)
        grouped.set(file, items)
      }
      for (const [file, entries] of grouped) collection.set(vscode.Uri.file(file), entries)
    }
  }
}
