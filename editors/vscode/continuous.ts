// All external work is explicit. A Den report describes an archive, never the active buffer.
import fs from 'node:fs/promises'
import path from 'node:path'
import {hash} from './core/text.ts'
import {run} from './core/process.ts'
import {diagnostics, packageFolder} from './rattle.ts'
import {pickAction} from './actions.ts'
import {projectCommands} from './project.ts'
import {boxTimeout} from './box-timeout.ts'
import type {Tool} from './core/process.ts'
import type {Options, Result, Snapshot, Tools} from './core/types.ts'
import type {Judged, Report} from './report.ts'

export const reports = new WeakMap<Result<Judged>, Report>()

type Job = {source?: {file: string, sha256: string}, file: string, line: number, function: string, verdict: string,
  given: string[], open: {text: string}[], why: {cause: string, message: string}[]}
type Conditional = Pick<Job, 'file' | 'line' | 'function' | 'given'> & {asked: {text: string}[]}
type Work = {scope: {lox?: string, proved_under?: Conditional[]} | null, format: string, unit: string | null, tool: string, report_sha256: string, items: Job[]}
type Command = (options: Options, args: string[]) => Tool

export function query(name: string) {
  if (!/^(?:rox:[a-zA-Z0-9_-]+(?:@[0-9]+\.[0-9]+\.[0-9]+(?:[-+][\w.+-]+)?)?|vox:[\w.+-]+)$/.test(name))
    throw Error('Enter rox:crate@version or vox:package.')
  return ['info', name, '--functions', '--json']
}

// Only use the shared setting when this extension declares it machine-scoped.
export async function ratCommand(extension: string, override: unknown, shared?: unknown) {
  const command = override || shared
  if (command) {
    if (typeof command !== 'string' || !path.isAbsolute(command)) throw Error('Choose an absolute path to Rat.')
    return command
  }
  const bundled = path.join(extension, 'rat', 'tool', 'bin', process.platform === 'win32' ? 'rat.exe' : 'rat')
  return (await fs.stat(bundled).catch(() => undefined))?.isFile() ? bundled : 'rat'
}

export function continuous(tools: Tools<Judged>, tool: Command) {
  const {register, window, options} = tools
  register('continuousProving', async () => pickAction(await import('vscode'), tools.context.extension.packageJSON.contributes.commands))
  let startDiagnostics: ReturnType<typeof diagnostics> | undefined
  async function ratTool(opts: Options, args: string[]): Promise<Tool> {
    const {extensionPath, packageJSON} = tools.context.extension
    const shared = [packageJSON.contributes.configuration].flat().some(s => s.properties?.['rat.executable']?.scope === 'machine')
    const configured = shared && (await import('vscode')).workspace.getConfiguration().get('rat.executable')
    return {...tool(opts, args), command: await ratCommand(extensionPath, opts.ratExecutable, configured)}
  }
  projectCommands(tools, tool, async opts => (await ratTool(opts, [])).command)
  const command = (key: string, action: (signal: AbortSignal) => Promise<void>) => register(key, async () => {
    const abort = new AbortController()
    const timeout = setTimeout(() => abort.abort(), 600_000)
    try {
      await action(abort.signal)
    } catch (e) {
      await window.showErrorMessage(abort.signal.aborted ? 'Rox timed out.' : String(e).slice(0, 1200))
    } finally { clearTimeout(timeout) }
  })
  async function show(data: unknown, beside = false) {
    const {workspace, ViewColumn} = await import('vscode')
    const doc = await workspace.openTextDocument({language: 'json', content: JSON.stringify(data, null, 2)})
    await window.showTextDocument(doc, beside ? {viewColumn: ViewColumn.Beside, preserveFocus: true} : {})
  }
  async function choose(text: string, signal: AbortSignal, expected?: string, snapshot?: Snapshot) {
    const done = await run(tool(options(), ['work', '-']), text, signal)
    if (done.status !== 0) throw Error(done.err.trim() || 'No work list.')
    const work: Work = JSON.parse(done.out)
    if (work.format !== 'rox-work-1' || !Array.isArray(work.items) || (expected && work.tool !== expected)) throw Error('Unexpected work list.')
    const lox = work.tool === 'lox' ? work.scope?.lox : undefined
    if (work.tool === 'lox' && !lox) throw Error('Lox version unknown. Use a Rox build that checks archived C++ contracts.')
    const conditional = lox ? work.scope?.proved_under || [] : []
    if (!work.items.length && !conditional.length) {
      await window.showInformationMessage((lox ? lox + '. ' : '') + 'This report lists no open functions. Build applicability was not checked.')
      return
    }
    const open = work.items.map(job => {
      const repeat = (lox || work.tool === 'box-antt') && job.why.find(w => w.cause === 'contract to be repeated')
      const admission = work.tool === 'box-antt' ? job.why.find(w => w.cause === 'unknown whether an input is admitted')?.message : undefined
      const timeout = (work.tool === 'box-antt' || work.tool === 'unirox') &&
        job.why.map(w => boxTimeout(w.message)).find(Boolean)
      const question = job.open.map(q => q.text).join(', ')
      const reason = (repeat && repeat.message) || admission || (!question && job.why[0]?.message)
      const failed = job.verdict === 'refuted'
      const example = failed && job.why.find(w => w.cause === 'counterexample')?.message
      const detail = [example, timeout, reason === example || (timeout && boxTimeout(reason)) ? undefined : reason,
        question, ...(lox ? job.given : [])].filter(Boolean).join(' · ')
      return {
        label: job.function, description: (repeat && !failed ? 'to be repeated' : job.verdict) + ' · ' + job.file + ':' + job.line,
        detail, job
      }
    })
    const proved = conditional.map(job => ({
      label: job.function, description: 'proved under conditions · ' + job.file + ':' + job.line,
      detail: job.given.join(' · '), job, conditional: true
    }))
    const choice = await window.showQuickPick([...open, ...proved], {
      title: (lox || work.unit || work.tool) + ' · Report only · Check build applicability separately', matchOnDetail: true, matchOnDescription: true
    })
    if (!choice) return
    signal.throwIfAborted()
    if ('conditional' in choice) {
      await show({lox, report_sha256: work.report_sha256, proved_under: choice.job})
      return
    }
    if (snapshot) {
      const {source, line} = choice.job
      const {workspace, Range} = await import('vscode')
      const current = () => tools.current()?.snapshot === snapshot
      if (!current() || source?.file !== snapshot.file || !Object.hasOwn(snapshot.files, source.file)
        || hash(snapshot.files[source.file]) !== source.sha256) throw Error('The check changed. Verify again.')
      const doc = await workspace.openTextDocument(path.join(snapshot.directory, snapshot.file))
      if (!current() || hash(doc.getText()) !== source.sha256 || line < 1 || line > doc.lineCount)
        throw Error('The source changed. Verify again.')
      await window.showTextDocument(doc, {selection: new Range(line - 1, 0, line - 1, 0)})
    }
    await show({format: 'rox-job-1', scope: work.scope, unit: work.unit, tool: work.tool, report_sha256: work.report_sha256, job: choice.job}, !!snapshot)
  }
  async function select(title: string) {
    const files = await window.showOpenDialog({title, canSelectMany: false})
    if (!files?.length) return
    if (files[0].scheme !== 'file') throw Error('Choose a saved local file.')
    return files[0].fsPath
  }
  command('reviewCurrent', async signal => {
    const current = tools.current()
    const report = current && reports.get(current.result)
    if (!report) throw Error('Verify a Rust file first.')
    await choose(JSON.stringify(report), signal, 'rox', current?.snapshot)
  })
  for (const [key, op, first, second] of [
    ['compareReports', 'compare', 'Select the independent baseline', 'Select the candidate'],
    ['checkReplay', 'status', 'Select the Rat replay receipt', 'Select the Rat package history']
  ]) command(key, async signal => {
    const before = await select(first)
    if (!before) return
    const after = await select(second)
    if (!after) return
    const done = await run(tool(options(), [op, before, after]), '', signal)
    if (op === 'compare' && done.status === 2 && done.out.trim()) {
      const blocked = JSON.parse(done.out)
      if (blocked.format === 'rox-compare-1' && ['lox', 'box-antt'].includes(blocked.tool) && blocked.passed === false && Array.isArray(blocked.withheld) && blocked.withheld.length) {
        const messages = blocked.withheld.map((w: {side: string, message: string}) => w.side + ' · ' + w.message)
        throw Error(messages.join('\n'))
      }
    }
    if (done.status !== 0 && done.status !== 1) throw Error(done.err.trim() || 'No comparison.')
    const result = JSON.parse(done.out)
    if (op === 'compare' && result.tool === 'lox' && !result.lox) throw Error('Lox version unknown. Use a Rox build that checks archived C++ contracts.')
    const passed = op === 'status' ? result.status === 'proved' : result.passed
    if (result.format !== 'rox-' + op + '-1' || passed !== (done.status === 0)) throw Error('Inconsistent comparison.')
    await show(result)
  })
  command('reviewReport', async signal => {
    const file = await select('Select a Rox, Box, Box AnTT, Lox or portable verdicts report')
    if (file) await choose(await fs.readFile(file, 'utf8'), signal)
  })
  command('reviewRelease', async signal => {
    const name = (await window.showInputBox({title: 'Ask Rat for a release report', placeHolder: 'rox:percent-encoding@2.3.2 or vox:package'}))?.trim()
    if (!name) return
    const opts = options()
    const done = await run(await ratTool(opts, query(name)), '', signal)
    if (done.status !== 0) throw Error(done.err.trim() || 'Rat gave no complete answer.')
    await choose(done.out, signal, name.split(':')[0])
  })
  command('verifyRattle', async signal => {
    const vscode = await import('vscode')
    const {workspace, ProgressLocation} = vscode
    const doc = window.activeTextEditor?.document
    if (!doc || doc.uri.scheme !== 'file' || !doc.fileName.endsWith('.rt')) throw Error('Open a local Rattle .rt file first.')
    const root = workspace.getWorkspaceFolder(doc.uri)?.uri.fsPath
    if (!root) throw Error('Open the Rattle project folder first.')
    const cwd = await packageFolder(root, doc.fileName)
    const dirty = () => workspace.textDocuments.some(d => d.isDirty && d.uri.scheme === 'file' && workspace.getWorkspaceFolder(d.uri)?.uri.fsPath === root)
    if (dirty()) throw Error('Save local edits before proving the locked package.')
    startDiagnostics ??= diagnostics(vscode, tools.context)
    const mark = startDiagnostics()
    const opts = options()
    const args = ['prove', '--locked', '--json', ...(opts.fresh ? ['--fresh'] : [])]
    const program = await ratTool(opts, args)
    const answer = await window.withProgress({location: ProgressLocation.Notification, title: 'Rat · Checking saved package', cancellable: true}, async (_, token) => {
      const cancel = new AbortController()
      const sub = token.onCancellationRequested(() => cancel.abort())
      try { return await run({...program, cwd}, '', AbortSignal.any([signal, cancel.signal])) }
      catch (error) { if (!cancel.signal.aborted) throw error }
      finally { sub.dispose() }
    })
    if (!answer) return
    if (!answer.out.trim() || ![0, 1, 2].includes(answer.status ?? -1)) throw Error(answer.err.trim() || 'No proof report.')
    const result = proofReport(answer.out, answer.status, answer.err, !!opts.fresh)
    if (!dirty()) await mark(cwd, result.report.packages)
    await show(result)
  })
}

export function proofReport(text: string, exit: number | null, error: string, fresh = false) {
  const result = JSON.parse(text)
  if (result.format !== 'rat-prove-1' || !Array.isArray(result.packages) || !result.packages.length) throw Error('Expected a Rat package proof report.')
  let expected = 0
  for (const p of result.packages) {
    if (!p.name || !p.version || !['proved', 'failed', 'unfinished', 'blocked'].includes(p.result) || p.proved !== (p.result === 'proved'))
      throw Error('Inconsistent package proof.')
    if (fresh && p.cached !== false) throw Error('Rat did not confirm a fresh check.')
    if (!p.proved && !expected) expected = p.result === 'unfinished' ? 2 : 1
  }
  if (expected !== exit) throw Error('Rat exit code disagrees with the proof report.')
  return {scope: 'Saved package at run time. No claim about current buffers, tests or executable.', exit, error, report: result}
}
