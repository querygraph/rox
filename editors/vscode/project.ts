// Project checks share Rox's claim selection, validation and interpretation.
// The editor owns the unsaved buffers and the lifetime of a displayed answer.
import fs from 'node:fs/promises'
import os from 'node:os'
import path from 'node:path'
import type * as VSCode from 'vscode'
import {run} from './core/process.ts'
import type {Tool, Ended} from './core/process.ts'
import {hash} from './core/text.ts'
import type {Options, Tools, Verdict} from './core/types.ts'
import type {Judged} from './report.ts'

type ProjectOp = 'check' | 'prove' | 'replay'
type BufferText = {fileName: string, text: string}
type Declared = {name: string, kind: string, owner: string, units: string[]}
type Claims = {format: 'rox-claim-list-1', claims: Declared[], manifest_sha256: string}
type Answer = Declared & {
  source: {file: string, line: number | null}, verdict: Verdict, statement: string, given: string[],
  checkers: string[], witness?: {checked_by: string[], inputs: Record<string, string>, results?: Record<string, string>, traps?: boolean}
}
type Report = {
  format: 'rox-claims-1', exit: number, sources: Record<string, string>,
  run: {operation: ProjectOp, selection: string[], claims: {name: string, run: string}[]},
  coverage: {declared: number, requested: number, proved: number},
  verdicts: {functions: {why: {message: string}[]}[]}, evidence: {claims: Answer[]}
}
type Command = (options: Options, args: string[]) => Tool

function relative(root: string, file: string) {
  const name = path.relative(root, file)
  return name && !path.isAbsolute(name) && !name.split(path.sep).includes('..') ? name.split(path.sep).join('/') : undefined
}

export async function projectFolder(folder: string, file?: string) {
  let current = file && relative(folder, file) ? path.dirname(file) : folder
  for (;;) {
    if (await fs.lstat(path.join(current, 'rox.toml')).then(f => f.isFile(), () => false)) return current
    if (current === folder || !relative(folder, current)) break
    current = path.dirname(current)
  }
  throw Error('Open a project with rox.toml or a file inside it.')
}

export async function requestProject(program: Tool, rat: string, op: ProjectOp | 'list-claims', names: string[],
  buffers: BufferText[], signal: AbortSignal): Promise<Ended> {
  const root = program.cwd
  const args = [op, '.', '--json', ...names.flatMap(name => ['--claim', name])]
  let overlay: string | undefined
  try {
    for (const {fileName, text} of buffers) {
      signal.throwIfAborted()
      const name = relative(root, fileName)
      if (!name) continue
      overlay ??= await fs.mkdtemp(path.join(os.tmpdir(), 'rox-overlay-'))
      const target = path.join(overlay, name)
      await fs.mkdir(path.dirname(target), {recursive: true})
      await fs.writeFile(target, text, {flag: 'wx', mode: 0o600})
    }
    if (overlay) args.push('--overlay', overlay)
    return await run({...program, args, env: {...program.env, ROX_RAT: rat}}, '', signal)
  } finally {
    if (overlay) await fs.rm(overlay, {recursive: true, force: true})
  }
}

function response(done: Ended) {
  let answer
  try { answer = JSON.parse(done.out) }
  catch { throw Error(done.err.trim() || 'Rox returned no project report.') }
  if (answer?.format === 'rox-claims-error-1') throw Error(answer.message)
  return answer
}

function validSource(name: string) {
  return typeof name === 'string' && !name.includes('\\') && !name.includes(':') &&
    name.split('/').every(part => part && part !== '.' && part !== '..')
}

export function readProject(done: Ended, op: ProjectOp, names: string[]): Report {
  const answer: Report = response(done)
  const rows = answer?.evidence?.claims
  if (answer?.format !== 'rox-claims-1' || answer.exit !== done.status || ![0, 1, 2].includes(answer.exit)
      || answer.run?.operation !== op || !Array.isArray(rows) || !rows.length || !answer.sources?.['rox.toml']
      || answer.coverage?.requested !== rows.length || answer.run.claims?.length !== rows.length
      || !Array.isArray(answer.verdicts?.functions) || !Array.isArray(answer.run.selection)
      || !Object.keys(answer.sources).every(validSource)
      || rows.filter(r => r.verdict === 'proved').length !== answer.coverage.proved
      || answer.coverage.declared < rows.length
      || JSON.stringify(rows.map(r => r.name)) !== JSON.stringify(answer.run.selection)
      || (names.length && JSON.stringify(names) !== JSON.stringify(answer.run.selection))
      || new Set(answer.run.selection).size !== rows.length
      || rows.some((r, i) => !r.name || !r.statement || !Array.isArray(r.given) || !Array.isArray(r.checkers)
        || r.name !== answer.run.claims[i]?.name || !Object.hasOwn(answer.sources, r.source?.file)
        || r.source.line != null && (!Number.isSafeInteger(r.source.line) || r.source.line < 1)
        || (r.verdict === 'refuted') !== !!r.witness
        || !['proved', 'refuted', 'unknown', 'open', 'partial'].includes(r.verdict)))
    throw Error('Incomplete or mismatched project report.')
  return answer
}

export function details(report: Report) {
  const {coverage, evidence, run} = report
  const lines = [`Rox · ${coverage.proved} of ${coverage.requested} requested claims proved · ${coverage.declared} declared`]
  const problems = report.verdicts.functions.flatMap(f => f.why.map(r => r.message))
  const rows = evidence.claims.map((row, index) => {
    const {file, line} = row.source
    const notes = problems.filter(s => s.startsWith(row.name + ' · '))
    const description = notes.join('\n') || row.statement
    lines.push('', `${row.name} · ${row.verdict} · ${run.claims[index].run} · ${file}:${line ?? '?'}`,
      `${row.owner} · ${row.kind} · ${row.units.join(' ↔ ')}`, row.statement)
    if (row.given.length) lines.push('Given ' + row.given.join(', '))
    const checked = row.witness?.checked_by || row.checkers
    if (checked.length) lines.push('Checked by ' + checked.join(', '))
    lines.push(...notes)
    return {file, line, verdict: row.verdict, name: row.name, description}
  })
  return {lines, rows}
}

// A job loses the right to publish as soon as another starts or an input changes.
export class ProjectSession {
  private current?: AbortController
  begin() {
    this.invalidate()
    this.current = new AbortController()
    return this.current.signal
  }
  invalidate() {
    this.current?.abort()
    this.current = undefined
  }
}

export function projectCommands(tools: Tools<Judged>, tool: Command, rat: (o: Options) => Promise<string>) {
  const {register, window} = tools
  const jobs = new ProjectSession()
  let watch: VSCode.Disposable | undefined
  let markers: VSCode.DiagnosticCollection | undefined
  let channel: VSCode.OutputChannel | undefined
  let current: Report | undefined
  let selection: {root: string, names: string[], manifest: string} | undefined

  function clear() {
    jobs.invalidate()
    current = undefined
    markers?.clear()
    channel?.clear()
    watch?.dispose()
    watch = undefined
  }

  function follow(v: typeof VSCode, root: string, buffers: BufferText[]) {
    if (!markers) {
      markers = v.languages.createDiagnosticCollection('rox-project')
      channel = window.createOutputChannel('Rox Project Claims')
      tools.context.subscriptions.push(markers, channel, {dispose: clear})
    }
    const watcher = v.workspace.createFileSystemWatcher(new v.RelativePattern(root, '**/*'))
    const onChange = (doc: VSCode.TextDocument) => {
      if (doc.uri.scheme === 'file' && relative(root, doc.fileName)) clear()
    }
    watch = v.Disposable.from(watcher, watcher.onDidChange(clear), watcher.onDidCreate(clear), watcher.onDidDelete(clear),
      v.workspace.onDidChangeTextDocument(e => { if (e.contentChanges.length) onChange(e.document) }),
      v.workspace.onDidSaveTextDocument(onChange), v.workspace.onDidCloseTextDocument(doc => {
        if (buffers.some(buffer => buffer.fileName === doc.fileName)) onChange(doc)
      }))
  }

  async function perform(op: ProjectOp | 'list-claims') {
    clear()
    const job = jobs.begin()
    const v = await import('vscode')
    if (!v.workspace.isTrusted) throw Error('Project checks require a trusted workspace.')
    const active = window.activeTextEditor?.document
    const folder = (active && v.workspace.getWorkspaceFolder(active.uri)) ||
      (v.workspace.workspaceFolders?.length === 1 ? v.workspace.workspaceFolders[0] : undefined)
    if (folder?.uri.scheme !== 'file') throw Error('Open a local project folder.')
    const root = await projectFolder(folder.uri.fsPath, active?.fileName)
    if (job.aborted) return
    const buffers = v.workspace.textDocuments.filter(d => d.uri.scheme === 'file' && d.isDirty && relative(root, d.fileName))
      .map(doc => ({fileName: doc.fileName, text: doc.getText()}))
    follow(v, root, buffers)
    const manifest = path.join(root, 'rox.toml')
    const digest = hash(buffers.find(b => b.fileName === manifest)?.text ?? await fs.readFile(manifest))
    if (job.aborted) return
    if (selection?.root !== root || selection.manifest !== digest) selection = undefined
    const opts = tools.options()
    const program = {...tool(opts, []), cwd: root}
    const executable = await rat(opts)
    if (job.aborted) return
    const names = op === 'list-claims' ? [] : selection?.names ?? []
    const request = op === 'check' && opts.fresh ? 'prove' : op
    const done = await window.withProgress({location: v.ProgressLocation.Notification, title: 'Rox · ' + request + ' · ' + path.basename(root),
      cancellable: true}, async (_, token) => {
      const cancel = new AbortController()
      const listener = token.onCancellationRequested(() => cancel.abort())
      try {
        return await requestProject(program, executable, request, names, buffers,
          AbortSignal.any([job, cancel.signal, AbortSignal.timeout(600_000)]))
      } catch (e) { if (!job.aborted && !cancel.signal.aborted) throw e }
      finally { listener.dispose() }
    })
    if (!done || job.aborted) return
    if (request === 'list-claims') {
      const list: Claims = response(done)
      if (done.status !== 0 || list.format !== 'rox-claim-list-1' || list.manifest_sha256 !== digest || !list.claims?.length)
        throw Error('The project changed. Choose the claims again.')
      const picked = await window.showQuickPick(list.claims.map(c => ({label: c.name, description: c.owner + ' · ' + c.kind,
        detail: c.units.join(' ↔ '), picked: !selection || selection.names.includes(c.name)})),
        {canPickMany: true, title: 'Choose claims for check, fresh proof and replay · Select all to reset'})
      if (job.aborted || !picked) return
      if (!picked.length) throw Error('Select at least one claim.')
      const chosen = list.claims.filter(c => picked.some(p => p.label === c.name)).map(c => c.name)
      selection = chosen.length === list.claims.length ? undefined : {root, manifest: digest, names: chosen}
      return
    }
    const report = readProject(done, request, names)
    if (report.sources['rox.toml'] !== digest) throw Error('The manifest changed during the check.')
    for (const [name, expected] of Object.entries(report.sources)) {
      const file = path.resolve(root, name)
      if (relative(root, file) !== name) throw Error('The report names a file outside the project.')
      const open = v.workspace.textDocuments.find(d => d.uri.scheme === 'file' && d.fileName === file && d.isDirty)
      if (hash(open?.getText() ?? await fs.readFile(file)) !== expected) throw Error('The source changed. Run the project check again.')
    }
    if (job.aborted) return
    const view = details(report)
    const byFile = new Map<string, VSCode.Diagnostic[]>()
    for (const row of view.rows) {
      if (row.verdict === 'proved' || !row.line) continue
      const pos = row.line - 1
      const mark = new v.Diagnostic(new v.Range(pos, 0, pos, 1), row.description,
        row.verdict === 'refuted' ? v.DiagnosticSeverity.Error : v.DiagnosticSeverity.Warning)
      mark.source = 'Rox'
      mark.code = row.name
      const existing = byFile.get(row.file) ?? []
      existing.push(mark)
      byFile.set(row.file, existing)
    }
    for (const [file, marks] of byFile) markers!.set(v.Uri.file(path.join(root, file)), marks)
    current = report
    channel!.appendLine(view.lines.join('\n'))
    channel!.show(true)
    return report
  }

  for (const [command, op] of [['checkProject', 'check'], ['proveProject', 'prove'], ['replayProject', 'replay'], ['selectClaims', 'list-claims']] as const) {
    register(command, async () => {
      try { return await perform(op) }
      catch (e) { void window.showErrorMessage(String(e).slice(0, 1400)) }
    })
  }
  register('showProjectEvidence', async () => {
    if (!current) return window.showInformationMessage('Check a project before inspecting its evidence.')
    const {workspace} = await import('vscode')
    const doc = await workspace.openTextDocument({language: 'json', content: JSON.stringify(current, null, 2)})
    return window.showTextDocument(doc)
  })
}
