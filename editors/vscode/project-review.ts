// Only the currently displayed, read-only statement can receive a decision.
// The CLI owns the digest. The shared store keeps the person's decision.
import fs from 'node:fs/promises'
import {readFileSync} from 'node:fs'
import {randomUUID} from 'node:crypto'
import path from 'node:path'
import type * as VSCode from 'vscode'
import * as core from './core/approvals.ts'
import {hash} from './core/text.ts'
import {boxTimeout} from './box-timeout.ts'
import type {Approval, Tools} from './core/types.ts'
import {compareStatements, comparisonViews, contractLines, fromExport, readExport} from './project-diff.ts'
import {changedFiles, claimFiles, fileDiffs, previousText, reviewFiles} from './project-files.ts'
import type {Report} from './project.ts'
import type {Judged} from './report.ts'

export type Statement = {
  name: string, digest: string | null, proof: string | null,
  contract: {
    name: string, kind: string, owner: string, statement: string, given: string[],
    subjects: {name: string, engine: string, source: string, symbol: string, target: string | null}[],
    spec: {path: string, sha256: string} | null, sites: {path: string, sha256: string} | null,
    scope: {unit: string, engine: string, target: string | null, flags: string[] | null, search: string[] | null}[]
  }
}
export type Current = {root: string, report: Report, files?: ReadonlyMap<string, Buffer>}
type Viewed = {uri: VSCode.Uri, project: Current, index?: number}
const manifest = (root: string) => path.join(root, 'rox.toml')

async function replaceFile(file: string, text: string) {
  const temp = file + '.' + randomUUID()
  try {
    await fs.writeFile(temp, text, {flag: 'wx', mode: 0o600})
    await fs.rename(temp, file)
  } finally { await fs.rm(temp, {force: true}) }
}

// Keep the same decisions when a user switches between the standalone
// extension and a combined build. Older standalone cores only have a
// Memento, which the development extension loses between test sessions.
export function reviewStore(folder: string, legacy: Pick<core.Store, 'get'>): core.Store {
  const shared = core as typeof core & {localReviews?: (dir: string, fallback: Pick<core.Store, 'get'>) => core.Store}
  if (shared.localReviews) return shared.localReviews(folder, legacy)
  const dir = path.join(folder, 'reviews')
  const file = (key: string) => path.join(dir, hash(key) + '.json')
  return {
    get(key) {
      let serialized: string
      try { serialized = readFileSync(file(key), 'utf8') }
      catch (error) {
        if ((error as NodeJS.ErrnoException).code === 'ENOENT') return legacy.get(key)
        throw error
      }
      const value = JSON.parse(serialized)
      if (value === null) return undefined
      if (typeof value?.digest !== 'string' || !value.sources || typeof value.sources !== 'object' ||
          (value.elsewhere !== undefined && value.elsewhere !== true))
        throw Error('Unreadable local review in ' + file(key))
      return value
    },
    async update(key, value) {
      await fs.mkdir(dir, {recursive: true, mode: 0o700})
      // Null records a deliberate removal, including for legacy approvals.
      await replaceFile(file(key), JSON.stringify(value ?? null))
    }
  }
}

export function decision(store: core.Approvals, root: string, rule: Statement) {
  const previous = store.get(manifest(root), rule.name) as (Approval & {elsewhere?: boolean}) | undefined
  if (!rule.digest) return 'unknown'
  return core.standing({digest: rule.digest}, previous?.elsewhere ? undefined : previous)
}

export function exportDecisions(store: core.Approvals, current: Current, file: string, before?: string) {
  const project = manifest(current.root)
  const relative = path.relative(path.dirname(file), project).split(path.sep).join('/')
  if (!core.portable(relative)) throw Error('Keep the export beside rox.toml or in a parent folder.')
  const pairs = current.report.statements.flatMap(rule => {
    if (decision(store, current.root, rule) !== 'approved') return []
    return [[rule.name, store.get(project, rule.name)] as const]
  })
  if (!pairs.length) throw Error('No current statements have been approved in this selection.')
  // An existing file is only the destination. Keep entries we have no
  // decision to update, without importing them into the local store.
  if (before !== undefined) readExport(relative, before)
  return core.exported('unirox', before, relative, Object.fromEntries(pairs))
}

function locations(project: Current, index: number) {
  const rule = project.report.statements[index]
  return [...claimFiles(rule), 'rox.toml'].filter(name => Object.hasOwn(project.report.sources, name))
}

// The CLI explains the counterexample and identifies who computed the
// returned value. Keep the checkers' contribution explicit in both views.
export function checkerLine(row: Report['evidence']['claims'][number]) {
  const checkers = row.witness?.checked_by ?? row.checkers
  if (!checkers.length) return
  const label = row.kind === 'postcondition-if-returns' && row.verdict === 'refuted'
    ? 'Normal return and failed clause checked by ' : 'Checked by '
  return label + checkers.join(', ')
}

export function claimReasons(report: Report, index: number) {
  const row = report.evidence.claims[index]
  const prefix = row.name + ' · '
  return report.verdicts.functions.flatMap(f => f.why)
    .filter(reason => reason.message.startsWith(prefix))
    .map(({message}) => {
      const timeout = row.owner === 'box' && row.verdict === 'unknown' && boxTimeout(message.slice(prefix.length))
      return timeout ? prefix + timeout : message
    })
}

export function statementText(store: core.Approvals, project: Current, index: number) {
  const {root, report} = project
  const row = report.evidence.claims[index]
  const rule = report.statements[index]
  const {contract} = rule
  const status = decision(store, root, rule)
  const lines = [rule.name + ' · ' + contract.owner + ' · ' + contract.kind, '',
    'Proof · ' + row.verdict + ' · ' + report.run.claims[index].run,
    'Statement review · ' + status, 'Approval records the requirement you intend. It leaves the proof result unchanged.',
    'Rox keeps a local copy of this claim’s files for comparison. The approval export omits those copies.',
    '', ...contractLines(contract)]
  if (rule.proof) lines.push('Proof companion ' + rule.proof)
  const old = store.get(manifest(root), rule.name)
  const changes = changedFiles(project, rule, old)
  if (changes.length) {
    lines.push('', 'Files changed since approval', ...changes)
    if (status === 'approved') lines.push('The statement still matches. Review the file edits and check the current proof result.')
  }
  if (rule.digest) lines.push('', 'Statement digest', rule.digest)
  lines.push('', 'Current evidence')
  if (row.counts) lines.push(`Blood checks · ${row.counts.proved} proved · ${row.counts.remaining} remaining`)
  for (const question of row.asked ?? []) lines.push(question.text + ' · ' + question.verdict)
  const reasons = claimReasons(report, index)
  lines.push(...reasons)
  const checked = checkerLine(row)
  if (checked) lines.push(checked)
  else if (!reasons.length && !row.asked?.length && !row.counts) lines.push('No checker result.')
  if (status === 'changed') {
    lines.push('', 'Previously approved statement')
    try { lines.push(compareStatements(old, rule).before) }
    catch (e) { lines.push(String(e), 'Saved digest', old?.digest ?? 'Unavailable') }
  }
  return lines.join('\n') + '\n'
}

export function projectReviews(tools: Tools<Judged>, current: () => Current | undefined, refresh: () => void) {
  const {window, register} = tools
  const diff = fileDiffs(tools.context)
  let store: core.Approvals | undefined
  let viewed: Viewed | undefined
  let events: VSCode.EventEmitter<VSCode.Uri> | undefined
  let comparisons: ReturnType<typeof comparisonViews> | undefined
  let serial = 0
  const same = (uri: VSCode.Uri | undefined) => !!viewed && current() === viewed.project && viewed.uri.toString() === uri?.toString()
  const active = () => same(window.activeTextEditor?.document.uri) ? viewed : undefined
  function local() {
    if (store) return store
    const {globalStorageUri, globalState} = tools.context
    store = new core.Approvals(reviewStore(globalStorageUri.fsPath, globalState), 'unirox')
    return store
  }
  function invalidate() {
    const previous = viewed
    viewed = undefined
    comparisons?.clear()
    if (previous) events?.fire(previous.uri)
  }
  function install(v: typeof VSCode) {
    if (events) return
    comparisons = comparisonViews(v, tools.context)
    events = new v.EventEmitter<VSCode.Uri>()
    tools.context.subscriptions.push(events, v.workspace.registerTextDocumentContentProvider('rox-claim', {
      onDidChange: events.event,
      provideTextDocumentContent(uri) {
        if (!same(uri) || !viewed) return 'This view has expired. Run a project check again.'
        const {project, index} = viewed
        return index === undefined ? JSON.stringify(project.report, null, 2) : statementText(local(), project, index)
      }
    }), v.languages.registerCodeLensProvider({scheme: 'rox-claim'}, {
      provideCodeLenses(document) {
        if (!same(document.uri) || !viewed || viewed.index === undefined) return []
        const {project, index} = viewed
        const rule = project.report.statements[index]
        const lens = (command: string, title: string, ...args: string[]) =>
          new v.CodeLens(new v.Range(0, 0, 0, 0), {command: 'rox.' + command, title, arguments: args})
        const actions: VSCode.CodeLens[] = []
        const old = local().get(manifest(project.root), rule.name)
        const changes = changedFiles(project, rule, old)
        if (rule.digest) {
          const status = decision(local(), project.root, rule)
          if (status === 'changed')
            actions.push(lens('compareProjectClaim', 'Compare approved ↔ current', rule.name, rule.digest))
          actions.push(lens('compareProjectExport', 'Compare with approval file…', rule.name, rule.digest))
          if (status !== 'approved') actions.push(lens('approveProjectClaim', '✓ Approve statement', rule.digest))
          else if (!Object.keys(old?.sources ?? {}).length)
            actions.push(lens('approveProjectClaim', 'Confirm statement and remember files', rule.digest))
        }
        for (const file of changes)
          actions.push(lens('compareProjectInput', 'Compare ' + file, file, viewed.uri.toString()))
        if (old) actions.push(lens('forgetProjectReview', 'Forget approval', rule.name))
        for (const file of locations(project, index))
          actions.push(lens('openProjectInput', 'Open ' + file, file))
        actions.push(lens('checkProject', 'Verify again'), lens('proveProject', 'Verify fresh'), lens('replayProject', 'Replay'))
        return actions
      }
    }))
  }
  const command = <T extends unknown[]>(key: string, run: (project: Current, v: typeof VSCode, ...args: T) => Promise<unknown>) =>
    register(key, async (...args: T) => {
      try {
        const v = await import('vscode')
        const project = current()
        if (!project || !v.workspace.isTrusted) throw Error('Check a project in a trusted workspace first.')
        return await run(project, v, ...args)
      } catch (e) { void window.showErrorMessage(String(e).slice(0, 1400)) }
    })

  async function show(project: Current, v: typeof VSCode, index?: number) {
    if (current() !== project) return
    install(v)
    invalidate()
    const file = index === undefined ? 'evidence.json' : 'statement.txt'
    const uri = v.Uri.from({scheme: 'rox-claim', path: '/' + file, query: String(++serial)})
    viewed = {project, index, uri}
    const doc = await v.workspace.openTextDocument(uri)
    if (same(uri)) await window.showTextDocument(doc, {preview: true})
  }
  command('showProjectEvidence', (project, v) => show(project, v))
  command('reviewProjectClaim', async (project, v, name?: string) => {
    const choices = project.report.statements.map((rule, index) => ({
      label: rule.name, detail: rule.contract.statement, index,
      description: project.report.evidence.claims[index].verdict + ' · review ' + decision(local(), project.root, rule)
    }))
    const picked = typeof name === 'string' ? choices.find(c => c.label === name)
      : await window.showQuickPick(choices, {title: 'Review a project statement', matchOnDetail: true})
    if (picked) await show(project, v, picked.index)
  })
  command('openProjectInput', async (project, v, name: string) => {
    const index = active()?.index
    if (index === undefined || !locations(project, index).includes(name)) return
    const source = project.report.evidence.claims[index].source
    const line = name === source.file && source.line ? source.line - 1 : 0
    const document = await v.workspace.openTextDocument(v.Uri.file(path.join(project.root, name)))
    if (current() === project) await window.showTextDocument(document, {preview: false, selection: new v.Range(line, 0, line, 0)})
  })
  command('compareProjectInput', async (project, v, file?: string, expected?: string) => {
    const view = active()
    if (view?.index === undefined || (expected && expected !== view.uri.toString())) return
    const rule = project.report.statements[view.index]
    const old = local().get(manifest(project.root), rule.name)
    const changes = changedFiles(project, rule, old)
    if (!changes.length) throw Error('No changed files with saved text for this claim.')
    const selected = file ?? (changes.length === 1 ? changes[0] : await window.showQuickPick(changes, {title: 'Compare a changed file'}))
    if (!selected || active() !== view || !changes.includes(selected)) return
    const before = previousText(old, selected)
    if (before !== undefined) return diff(v, rule.name, selected, before, v.Uri.file(path.join(project.root, selected)))
  })
  for (const action of ['compareProjectClaim', 'compareProjectExport'] as const) {
    command(action, async (project, v, name?: string, digest?: string, file?: VSCode.Uri) => {
      const view = active()
      if (view?.index === undefined) throw Error('Open the current statement with Review Project Claim first.')
      const rule = project.report.statements[view.index]
      if (!rule.digest || (name !== undefined && name !== rule.name) || (digest !== undefined && digest !== rule.digest))
        throw Error('Review the current statement again.')
      if (action === 'compareProjectClaim') {
        if (decision(local(), project.root, rule) !== 'changed') throw Error('There is no changed local approval for this claim.')
        const old = local().get(manifest(project.root), rule.name)
        return comparisons!.show(rule.name, 'Approved', compareStatements(old, rule))
      }
      const uri = file ?? (await window.showOpenDialog({canSelectMany: false, filters: {JSON: ['json']},
        defaultUri: v.Uri.file(project.root), title: 'Compare with a project approval file without importing decisions'}))?.[0]
      if (!uri || active() !== view) return
      if (uri.scheme !== 'file' || path.extname(uri.fsPath) !== '.json' || !(await fs.lstat(uri.fsPath)).isFile())
        throw Error('Choose a regular local JSON file for comparison.')
      const json = await fs.readFile(uri.fsPath, 'utf8')
      if (active() !== view) return
      return comparisons!.show(rule.name, 'Export', fromExport(project.root, uri.fsPath, json, rule))
    })
  }
  for (const action of ['approveProjectClaim', 'forgetProjectReview'] as const) {
    command(action, async (project, _v, expected?: string) => {
      const view = active()
      if (view?.index === undefined) throw Error('Open the current statement with Review Project Claim first.')
      const rule = project.report.statements[view.index]
      const {name, digest, contract} = rule
      const file = manifest(project.root)
      if (action === 'approveProjectClaim') {
        if (!digest || (expected !== undefined && expected !== digest)) throw Error('This statement cannot be approved.')
        const old = local().get(file, name)
        if (decision(local(), project.root, rule) === 'approved' && changedFiles(project, rule, old).length) {
          const answer = await window.showWarningMessage('Replace the local files used for comparison?', {
            modal: true, detail: 'The statement is already approved. This replaces the earlier file copies with the checked text.'
          }, 'Replace')
          if (answer !== 'Replace' || active() !== view) return
        }
        await local().approve(file, name, {digest, contract}, {files: reviewFiles(project, rule)})
      } else {
        if (expected !== undefined && expected !== name) throw Error('This is a different statement.')
        await local().forget(file, name)
      }
      if (current() === project) {
        comparisons?.clear()
        events!.fire(view.uri)
        refresh()
      }
      return action === 'approveProjectClaim' ? digest : true
    })
  }
  command('exportProjectReviews', async (project, v, destination?: VSCode.Uri) => {
    const uri = destination ?? await window.showSaveDialog({defaultUri: v.Uri.file(path.join(project.root, 'approved-claims.json')),
      filters: {JSON: ['json']}, saveLabel: 'Export approved statements'})
    if (!uri || current() !== project) return
    if (uri.scheme !== 'file' || path.extname(uri.fsPath) !== '.json') throw Error('Choose a local JSON file for the export.')
    const file = uri.fsPath
    if (Object.keys(project.report.sources).some(name => path.join(project.root, name) === file)) throw Error('Choose a file outside the project inputs.')
    const previous = await fs.lstat(file).catch((e: NodeJS.ErrnoException) => {
      if (e.code !== 'ENOENT') throw e
    })
    if (previous && !previous.isFile()) throw Error('Choose a regular file for the export.')
    const before = previous ? await fs.readFile(file, 'utf8') : undefined
    const text = exportDecisions(local(), project, file, before)
    if (before !== undefined) {
      const choice = await window.showWarningMessage('Update the existing project review?', {
        modal: true, detail: 'Update locally approved statements in this selection. Keep all other entries in the file.'
      }, 'Update')
      if (choice !== 'Update' || current() !== project) return
      if (await fs.readFile(file, 'utf8') !== before || exportDecisions(local(), project, file, before) !== text)
        throw Error('The file or your approvals changed. Export again.')
    }
    if (current() !== project) return
    if (previous) await replaceFile(file, text)
    else await fs.writeFile(file, text, {flag: 'wx', mode: 0o600})
    return JSON.parse(text).rules.length
  })
  async function compareFile(v: typeof VSCode, root: string, file: string, doc: VSCode.TextDocument, names: string[]) {
    const options = names.flatMap(name => {
      const before = previousText(local().get(manifest(root), name), file)
      return before === undefined ? [] : [{label: name, before}]
    })
    if (!options.length) throw Error('No local text at approval for this file. Check the project and confirm a statement to remember its files.')
    const choice = options.length === 1 ? options[0] : await window.showQuickPick(options, {title: 'Compare with the file at approval of…'})
    if (!choice || window.activeTextEditor?.document !== doc || doc.isClosed) return
    if (previousText(local().get(manifest(root), choice.label), file) !== choice.before)
      throw Error('The approval changed. Compare the file again.')
    return diff(v, choice.label, file, choice.before, doc.uri)
  }
  return {invalidate, compareFile, activeFolder: () => active()?.project.root,
    decision: (root: string, rule: Statement) => decision(local(), root, rule)}
}
