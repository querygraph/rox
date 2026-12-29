// Project checks share Rox's claim selection, validation and interpretation.
// The editor owns the unsaved buffers and the lifetime of a displayed answer.
import fs from 'node:fs/promises'
import os from 'node:os'
import path from 'node:path'
import type * as VSCode from 'vscode'
import {run} from './core/process.ts'
import type {Tool, Ended} from './core/process.ts'
import {hash} from './core/text.ts'
import {checkerLine, projectReviews} from './project-review.ts'
import {readableContract} from './project-diff.ts'
import {claimFiles} from './project-files.ts'
import type {Current, Statement} from './project-review.ts'
import type {Options, Tools, Verdict} from './core/types.ts'
import type {Judged} from './report.ts'

type ProjectOp = 'check' | 'prove' | 'replay'
type BufferText = {fileName: string, text: string}
type Declared = {name: string, kind: string, owner: string, units: string[]}
type Claims = {
  format: 'rox-claim-list-1', declared: number, manifest_sha256: string,
  units: {source: string}[], claims: (Declared & {spec?: string, proof?: string})[]
}
type UnitCoverage = {declared: number, selected: number, names: string[], without_claim: string[]}
type Answer = Declared & {
  source: {file: string, line: number | null}, verdict: Verdict, statement: string, given: string[],
  asked?: {text: string, verdict: Verdict}[],
  counts?: {proved: number, remaining: number},
  checkers: string[], witness?: {
    checked_by: string[], inputs: Record<string, string>,
    results?: Record<string, string>, returned?: Record<string, string>, traps?: boolean
  }
}
export type Report = {
  format: 'rox-claims-1', exit: number, sources: Record<string, string>,
  statements: Statement[],
  run: {operation: ProjectOp, selection: string[], claims: {name: string, run: string}[]},
  coverage: {declared: number, requested: number, proved: number, units?: UnitCoverage},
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
  buffers: BufferText[], signal: AbortSignal, file?: string): Promise<Ended> {
  const root = program.cwd
  const args = [op, '.', '--json', ...names.flatMap(name => ['--claim', name])]
  if (file !== undefined) args.push('--file', file)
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
      || !Array.isArray(answer.statements) || answer.statements.length !== rows.length
      || !Object.keys(answer.sources).every(validSource)
      || rows.filter(r => r.verdict === 'proved').length !== answer.coverage.proved
      || !Number.isSafeInteger(answer.coverage.declared) || answer.coverage.declared < rows.length
      || (!names.length && answer.coverage.declared !== rows.length)
      || JSON.stringify(rows.map(r => r.name)) !== JSON.stringify(answer.run.selection)
      || (names.length && (names.length !== rows.length || rows.some(row => !names.includes(row.name))))
      || new Set(answer.run.selection).size !== rows.length
      || answer.statements.some(({contract, digest, name}, i) => name !== rows[i].name || contract.name !== name
        || contract.statement !== rows[i].statement || contract.owner !== rows[i].owner || contract.kind !== rows[i].kind
        || JSON.stringify(contract.given) !== JSON.stringify(rows[i].given)
        || !readableContract(contract)
        || contract.subjects[0].source !== rows[i].source.file
        || digest !== (rows[i].verdict === 'unknown' ? null : hash(JSON.stringify(contract))))
      || rows.some((r, i) => !r.name || !r.statement || !Array.isArray(r.units) || !r.units.length || !Array.isArray(r.given) || !Array.isArray(r.checkers)
        || r.name !== answer.run.claims[i]?.name || !Object.hasOwn(answer.sources, r.source?.file)
        || r.source.line != null && (!Number.isSafeInteger(r.source.line) || r.source.line < 1)
        || (r.verdict === 'refuted') !== !!r.witness
        || !['proved', 'refuted', 'unknown', 'open', 'partial'].includes(r.verdict)))
    throw Error('Incomplete or mismatched project report.')
  const units = answer.coverage.units
  if (units !== undefined) {
    const mentioned = new Set(rows.flatMap(r => r.units))
    if (!Number.isSafeInteger(units?.declared) || units.selected !== mentioned.size ||
        !Array.isArray(units.names) || !Array.isArray(units.without_claim) ||
        units.names.length !== mentioned.size || units.names.some(name => !mentioned.has(name)) ||
        new Set([...units.names, ...units.without_claim]).size !== units.selected + units.without_claim.length ||
        units.selected + units.without_claim.length > units.declared)
      throw Error('Inconsistent coverage of declared units.')
  }
  return answer
}

export function details(report: Report, decision?: (statement: Statement) => string) {
  const {coverage, evidence, run} = report
  const lines = [`Rox · ${coverage.proved} of ${coverage.requested} requested claims proved · ${coverage.declared} declared`]
  if (coverage.units) {
    const {selected, declared, without_claim} = coverage.units
    lines.push(`Selected claims mention ${selected} of ${declared} units declared in rox.toml.`)
    for (const name of without_claim) lines.push(`No declared claim mentions ${name}.`)
  }
  const problems = report.verdicts.functions.flatMap(f => f.why.map(r => r.message))
  const rows = evidence.claims.map((row, index) => {
    const {file, line} = row.source
    const notes = problems.filter(s => s.startsWith(row.name + ' · '))
    const description = notes.join('\n') || row.statement
    lines.push('', `${row.name} · ${row.verdict} · ${run.claims[index].run} · ${file}:${line ?? '?'}`,
      `${row.owner} · ${row.kind} · ${row.units.join(' ↔ ')}`, row.statement)
    if (row.given.length) lines.push('Given ' + row.given.join(', '))
    if (row.counts) lines.push(`Blood checks · ${row.counts.proved} proved · ${row.counts.remaining} remaining`)
    for (const question of row.asked ?? []) lines.push(question.text + ' · ' + question.verdict)
    const checked = checkerLine(row)
    if (checked) lines.push(checked)
    if (decision) lines.push('Statement review · ' + decision(report.statements[index]))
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

// VS Code can report the creation of existing workspace files several
// seconds after opening a folder. Reconcile those events with the exact
// inputs of this run. Edits, saves and deletions still cancel immediately.
export class ProjectInputs {
  private additions = new Set<string>()
  private checked?: Record<string, string>
  private existing = new Map<string, {id: string, directory: boolean}>()
  private overlays = new Set<string>()
  private readonly root: string
  constructor(root: string) { this.root = root }

  // Opening a folder can emit a delayed batch for the root, directories
  // and files together. Remember only known paths before launching Rox.
  // The saved file under a dirty buffer may differ from the checked text.
  async remember(paths: Iterable<string>) {
    const folders = new Set([''])
    for (const name of new Set(paths)) {
      if (!validSource(name) || relative(this.root, path.resolve(this.root, name)) !== name) continue
      for (let i = name.indexOf('/'); i >= 0; i = name.indexOf('/', i + 1)) folders.add(name.slice(0, i))
      const id = await this.identity(name)
      if (id) this.existing.set(name, {id, directory: false})
    }
    for (const name of folders) {
      const id = await this.identity(name, true)
      if (id) this.existing.set(name, {id, directory: true})
    }
  }

  private async unchanged(name: string) {
    const old = this.existing.get(name)
    return !!old && old.id === await this.identity(name, old.directory)
  }

  async created(file: string) {
    const name = file === this.root ? '' : relative(this.root, file)
    if (name === undefined || (name !== '' && !validSource(name))) return false
    if (!this.checked) {
      this.additions.add(name)
      return true
    }
    if (!Object.hasOwn(this.checked, name) || this.overlays.has(name)) return this.unchanged(name)
    if (this.existing.has(name) && !await this.unchanged(name)) return false
    try {
      return !!await this.identity(name) && hash(await fs.readFile(file)) === this.checked[name]
    } catch { return false }
  }

  private async identity(name: string, directory = false) {
    try {
      let dir = this.root
      const parts = []
      for (const part of name.split('/').slice(0, -1)) {
        dir = path.join(dir, part)
        const info = await fs.lstat(dir, {bigint: true})
        if (!info.isDirectory()) return
        parts.push(info.dev, info.ino)
      }
      const info = await fs.lstat(name ? path.join(this.root, name) : this.root, {bigint: true})
      if (directory ? info.isDirectory() : info.isFile())
        return [...parts, info.dev, info.ino, info.ctimeNs, info.mtimeNs, info.size].join('/')
    } catch { return }
  }

  async verify(sources: Record<string, string>, unsaved: (file: string) => string | undefined, keep = new Set<string>()) {
    // Invalidate on any new event during the final reads.
    this.checked = {}
    const files = new Map<string, Buffer>()
    for (const name of this.additions) {
      const known = this.existing.has(name) ? await this.unchanged(name) : Object.hasOwn(sources, name) && await this.identity(name)
      if (!known) throw Error(`The project changed. A new input appeared at ${name || 'the project root'}. Run the project check again.`)
    }
    for (const [name, expected] of Object.entries(sources)) {
      const file = path.resolve(this.root, name)
      if (relative(this.root, file) !== name) throw Error('The report names a file outside the project.')
      const buffer = unsaved(file)
      if (buffer !== undefined) this.overlays.add(name)
      const data = buffer ?? await fs.readFile(file)
      if (hash(data) !== expected)
        throw Error(`The source changed. Check ${name} and run the project check again.`)
      if (keep.has(name)) files.set(name, typeof data === 'string' ? Buffer.from(data) : data)
    }
    this.checked = sources
    return files
  }
}

export function projectCommands(tools: Tools<Judged>, tool: Command, rat: (o: Options) => Promise<string>) {
  const {register, window} = tools
  const jobs = new ProjectSession()
  let watch: VSCode.Disposable | undefined
  let markers: VSCode.DiagnosticCollection | undefined
  let channel: VSCode.OutputChannel | undefined
  let current: Current | undefined
  const selections = new Map<string, {names: string[], files: Set<string>}>()
  const reviews = projectReviews(tools, () => current, display)

  function display() {
    if (!current) return
    const {root, report} = current
    const view = details(report, rule => reviews.decision(root, rule))
    channel!.clear()
    channel!.appendLine(view.lines.join('\n'))
  }

  function clear() {
    jobs.invalidate()
    current = undefined
    reviews.invalidate()
    markers?.clear()
    channel?.clear()
    watch?.dispose()
    watch = undefined
  }

  function follow(v: typeof VSCode, root: string, buffers: BufferText[], job: AbortSignal, op: ProjectOp | 'list-claims', inputs?: ProjectInputs) {
    if (!markers) {
      markers = v.languages.createDiagnosticCollection('rox-project')
      channel = window.createOutputChannel('Rox Project Claims')
      tools.context.subscriptions.push(markers, channel, {dispose: clear})
    }
    const watcher = v.workspace.createFileSystemWatcher(new v.RelativePattern(root, '**/*'))
    const changed = (reason: string, uri: VSCode.Uri) => {
      // An old watcher may finish its asynchronous lookup during a new job.
      if (job.aborted) return
      const running = !current
      clear()
      if (running) channel?.appendLine(`Rox · ${op} · Canceled. ${relative(root, uri.fsPath) ?? 'Project'} ${reason}.`)
    }
    const onChange = (doc: VSCode.TextDocument) => {
      if (doc.uri.scheme === 'file' && relative(root, doc.fileName)) changed('changed in the editor', doc.uri)
    }
    watch = v.Disposable.from(watcher, watcher.onDidChange(uri => changed('changed on disk', uri)), watcher.onDidCreate(async uri => {
      if (!await inputs?.created(uri.fsPath)) changed('appeared on disk', uri)
    }), watcher.onDidDelete(uri => changed('was deleted', uri)),
      v.workspace.onDidChangeTextDocument(e => { if (e.contentChanges.length) onChange(e.document) }),
      v.workspace.onDidSaveTextDocument(onChange), v.workspace.onDidCloseTextDocument(doc => {
        if (buffers.some(buffer => buffer.fileName === doc.fileName)) onChange(doc)
      }))
  }

  // A work-in-progress theorem may not parse. Read just the manifest.
  // This lookup must leave the project's answer and claim selection alone.
  register('compareProjectFile', async () => {
    try {
      const v = await import('vscode')
      const doc = window.activeTextEditor?.document
      if (!v.workspace.isTrusted || doc?.uri.scheme !== 'file') throw Error('Open a local project file in a trusted workspace.')
      const folder = v.workspace.getWorkspaceFolder(doc.uri)
      if (!folder) throw Error('Open a file inside the project.')
      const root = await projectFolder(folder.uri.fsPath, doc.fileName)
      const file = relative(root, doc.fileName)
      if (!file) return
      const manifest = path.join(root, 'rox.toml')
      const read = async () => v.workspace.textDocuments.find(d => d.uri.scheme === 'file' && d.fileName === manifest && d.isDirty)?.getText()
        ?? await fs.readFile(manifest, 'utf8')
      const text = await read()
      const result = await requestProject({...tool(tools.options(), []), cwd: root}, '', 'list-claims', [],
        [{fileName: manifest, text}], AbortSignal.timeout(30_000), file)
      const list: Claims = response(result)
      if (result.status !== 0 || list.format !== 'rox-claim-list-1' || list.manifest_sha256 !== hash(text) || !list.claims?.length || text !== await read())
        throw Error('The project changed. Compare the file again.')
      if (doc === window.activeTextEditor?.document) return await reviews.compareFile(v, root, file, doc, list.claims.map(c => c.name))
    } catch (e) { void window.showErrorMessage(String(e).slice(0, 1400)) }
  })

  async function perform(op: ProjectOp | 'list-claims', requested?: string[] | 'current-file') {
    const reviewed = reviews.activeFolder()
    clear()
    const job = jobs.begin()
    const v = await import('vscode')
    if (!v.workspace.isTrusted) throw Error('Project checks require a trusted workspace.')
    const active = window.activeTextEditor?.document
    const folder = (reviewed && v.workspace.getWorkspaceFolder(v.Uri.file(reviewed))) ||
      (active && v.workspace.getWorkspaceFolder(active.uri)) ||
      (v.workspace.workspaceFolders?.length === 1 ? v.workspace.workspaceFolders[0] : undefined)
    if (folder?.uri.scheme !== 'file') throw Error('Open a local project folder.')
    const root = await projectFolder(folder.uri.fsPath, reviewed ? path.join(reviewed, 'rox.toml') : active?.fileName)
    if (job.aborted) return
    const file = requested === 'current-file' && active?.uri.scheme === 'file' ? relative(root, active.fileName) : undefined
    if (requested === 'current-file' && !file) throw Error('Open a project source, specification or proof first.')
    const buffers = v.workspace.textDocuments.filter(d => d.uri.scheme === 'file' && d.isDirty && relative(root, d.fileName))
      .map(doc => ({fileName: doc.fileName, text: doc.getText()}))
    const inputs = new ProjectInputs(root)
    follow(v, root, buffers, job, op, op === 'list-claims' ? undefined : inputs)
    const manifest = path.join(root, 'rox.toml')
    const digest = hash(buffers.find(b => b.fileName === manifest)?.text ?? await fs.readFile(manifest))
    if (job.aborted) return
    // Keep an explicit selection when the manifest is edited. Rox checks the
    // names against the new manifest and refuses an unknown or missing claim.
    const selected = selections.get(root)
    const selection = selected?.names
    if (op !== 'list-claims') {
      const known = new Set(selected?.files)
      known.add('rox.toml')
      for (const doc of v.workspace.textDocuments) {
        const name = doc.uri.scheme === 'file' && relative(root, doc.fileName)
        if (name) known.add(name)
      }
      await inputs.remember(known)
    }
    if (job.aborted) return
    const opts = tools.options()
    const program = {...tool(opts, []), cwd: root}
    const executable = op === 'list-claims' ? '' : await rat(opts)
    if (job.aborted) return
    const names = op === 'list-claims' ? [] : selection ?? []
    const request = op === 'check' && opts.fresh ? 'prove' : op
    const done = await window.withProgress({location: v.ProgressLocation.Notification, title: 'Rox · ' + request + ' · ' + path.basename(root),
      cancellable: true}, async (_, token) => {
      const cancel = new AbortController()
      const listener = token.onCancellationRequested(() => cancel.abort())
      try {
        return await requestProject(program, executable, request, names, buffers,
          AbortSignal.any([job, cancel.signal, AbortSignal.timeout(600_000)]), file)
      } catch (e) { if (!job.aborted && !cancel.signal.aborted) throw e }
      finally { listener.dispose() }
    })
    if (!done || job.aborted) return
    if (request === 'list-claims') {
      const list: Claims = response(done)
      if (done.status !== 0 || list.format !== 'rox-claim-list-1' || list.manifest_sha256 !== digest || !list.claims?.length)
        throw Error('The project changed. Choose the claims again.')
      const files = new Set(list.units.map(u => u.source))
      for (const claim of list.claims) {
        if (claim.spec) files.add(claim.spec)
        if (claim.proof) files.add(claim.proof)
      }
      if (requested === 'current-file') {
        const chosen = list.claims.map(c => c.name)
        if (!Number.isSafeInteger(list.declared) || list.declared < chosen.length || new Set(chosen).size !== chosen.length)
          throw Error('Rox could not identify the claims for this file.')
        selections.set(root, {names: chosen, files})
        void window.showInformationMessage(`Selected ${chosen.length} of ${list.declared} project claims for ${file}. Check, prove or replay this selection.`)
        return [...chosen]
      }
      const picked = requested ?? (await window.showQuickPick(list.claims.map(c => ({label: c.name, description: c.owner + ' · ' + c.kind,
        detail: c.units.join(' ↔ '), picked: !selection || selection.includes(c.name)})),
        {canPickMany: true, title: 'Choose claims for check, fresh proof and replay · Select all to reset'}))?.map(p => p.label)
      if (job.aborted || !picked) return
      if (!picked.length) throw Error('Select at least one claim.')
      const chosen = list.claims.filter(c => picked.includes(c.name)).map(c => c.name)
      if (chosen.length !== picked.length) throw Error('Choose each declared claim at most once.')
      if (chosen.length === list.claims.length) selections.delete(root)
      else selections.set(root, {names: chosen, files})
      return [...chosen]
    }
    const report = readProject(done, request, names)
    if (report.sources['rox.toml'] !== digest) throw Error('The manifest changed during the check.')
    const files = await inputs.verify(report.sources, file => v.workspace.textDocuments.find(d =>
      d.uri.scheme === 'file' && d.fileName === file && d.isDirty)?.getText(), new Set(report.statements.flatMap(claimFiles)))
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
    current = {root, report, files}
    display()
    channel!.show(true)
    // Another extension can invoke this command. Keep the reviewable copy private.
    return structuredClone(report)
  }

  for (const [command, op] of [['checkProject', 'check'], ['proveProject', 'prove'], ['replayProject', 'replay'],
    ['selectClaims', 'list-claims'], ['selectFileClaims', 'list-claims']] as const) {
    register(command, async (names?: unknown) => {
      try { return await perform(op, command === 'selectFileClaims' ? 'current-file' : op === 'list-claims' && Array.isArray(names) ? names : undefined) }
      catch (e) {
        // A transient notice can disappear before a long replay is inspected.
        // The next command clears this channel together with its old verdicts.
        const message = String(e).slice(0, 1400)
        channel?.appendLine(`Rox · ${op} · ${message}`)
        void window.showErrorMessage(message)
      }
    })
  }
}
