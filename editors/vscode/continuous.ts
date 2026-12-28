// All external work is explicit. A Den report describes an archive, never the active buffer.
import fs from 'node:fs/promises'
import path from 'node:path'
import {hash} from './core/text.ts'
import {run} from './core/process.ts'
import type {Tool} from './core/process.ts'
import type {Options, Result, Snapshot, Tools} from './core/types.ts'
import type {Judged, Report} from './report.ts'

export const reports = new WeakMap<Result<Judged>, Report>()

type Job = {source?: {file: string, sha256: string}, file: string, line: number, function: string, verdict: string,
  open: {text: string}[], why: {message: string}[]}
type Work = {scope: unknown, format: string, unit: string | null, tool: string, report_sha256: string, items: Job[]}
type Command = (options: Options, args: string[]) => Tool

export function query(name: string) {
  if (!/^(?:rox:[a-zA-Z0-9_-]+(?:@[0-9]+\.[0-9]+\.[0-9]+(?:[-+][\w.+-]+)?)?|vox:[\w.+-]+)$/.test(name))
    throw Error('Enter rox:crate@version or vox:package.')
  return ['info', name, '--functions', '--json']
}

function ratTool(base: Tool, options: Options, args: string[], cwd = base.cwd): Tool {
  const command = options.ratExecutable || 'rat'
  if (typeof command !== 'string' || (command !== 'rat' && !path.isAbsolute(command))) throw Error('Choose an absolute path for rox.ratExecutable.')
  return {...base, command, args, cwd}
}

async function rat(base: Tool, options: Options, args: string[], signal: AbortSignal) {
  const done = await run(ratTool(base, options, args), '', signal)
  if (done.status !== 0) throw Error(done.err.trim() || 'Rat gave no complete answer.')
  return done.out
}

export function continuous(tools: Tools<Judged>, tool: Command) {
  const {register, window, options} = tools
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
    if (!work.items.length) { await window.showInformationMessage('This report lists no open functions. Build applicability was not checked.'); return }
    const choice = await window.showQuickPick(work.items.map(job => ({
      label: job.function, description: job.verdict + ' · ' + job.file + ':' + job.line,
      detail: job.open.map(q => q.text).join(', ') || job.why[0]?.message, job
    })), {title: (work.unit || work.tool) + ' · Report only · Check build applicability separately', matchOnDetail: true, matchOnDescription: true})
    if (!choice) return
    signal.throwIfAborted()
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
    if (done.status !== 0 && done.status !== 1) throw Error(done.err.trim() || 'No comparison.')
    const result = JSON.parse(done.out)
    const passed = op === 'status' ? result.status === 'proved' : result.passed
    if (result.format !== 'rox-' + op + '-1' || passed !== (done.status === 0)) throw Error('Inconsistent comparison.')
    await show(result)
  })
  command('reviewReport', async signal => {
    const file = await select('Select a verdicts-1 or Rox check report')
    if (file) await choose(await fs.readFile(file, 'utf8'), signal)
  })
  command('reviewRelease', async signal => {
    const name = (await window.showInputBox({title: 'Ask Rat for a release report', placeHolder: 'rox:percent-encoding@2.3.2 or vox:package'}))?.trim()
    if (!name) return
    const opts = options()
    await choose(await rat(tool(opts, []), opts, query(name), signal), signal, name.split(':')[0])
  })
  command('verifyRattle', async signal => {
    const {workspace, ProgressLocation} = await import('vscode')
    const doc = window.activeTextEditor?.document
    if (!doc || doc.uri.scheme !== 'file' || !doc.fileName.endsWith('.rt')) throw Error('Open a local Rattle .rt file first.')
    const root = workspace.getWorkspaceFolder(doc.uri)?.uri.fsPath
    if (!root) throw Error('Open the Rattle project folder first.')
    let cwd = path.dirname(doc.fileName)
    while (!(await fs.stat(path.join(cwd, 'rat.toml')).catch(() => undefined))?.isFile()) {
      if (cwd === root || path.dirname(cwd) === cwd) throw Error('No rat.toml in this workspace.')
      cwd = path.dirname(cwd)
    }
    const dirty = () => workspace.textDocuments.some(d => d.isDirty && d.uri.scheme === 'file' && d.fileName.startsWith(root + path.sep))
    if (dirty()) throw Error('Save local edits before proving the locked package.')
    const opts = options()
    const args = ['prove', '--locked', '--json', ...(opts.fresh ? ['--fresh'] : [])]
    const answer = await window.withProgress({location: ProgressLocation.Notification, title: 'Rat · Checking saved package', cancellable: true}, async (_, token) => {
      const cancel = new AbortController()
      const sub = token.onCancellationRequested(() => cancel.abort())
      try { return await run(ratTool(tool(opts, []), opts, args, cwd), '', AbortSignal.any([signal, cancel.signal])) }
      finally { sub.dispose() }
    })
    if (!answer.out.trim() || ![0, 1, 2].includes(answer.status ?? -1)) throw Error(answer.err.trim() || 'No proof report.')
    await show(proofReport(answer.out, answer.status, answer.err, !!opts.fresh))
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
