// Everything about verifying in an editor that isn't about one language. An adapter supplies the rest.
// types.ts says what an adapter has, and test/toy/adapter.ts is the smallest one.
import {constants} from 'node:fs'
import fs from 'node:fs/promises'
import path from 'node:path'
import {performance} from 'node:perf_hooks'
import * as vscode from 'vscode'
import {commands, window, workspace} from 'vscode'
import {Approvals, changes, exported, standing} from './approvals.ts'
import {documents} from './documents.ts'
import {Outline} from './outline.ts'
import * as snapshots from './snapshots.ts'
import * as text from './text.ts'
import type {Item} from './text.ts'
import type {Adapter, Failure, Found, FunctionList, Options, Place, Problem, Result, Row, Snapshot} from './types.ts'
import {checked, headline, summary, verdicts} from './verdicts.ts'
import {Results} from './view.ts'

/** A request to verify. It has no `id` until a function is chosen. */
interface Attempt {file: string, id?: string, shown: string, whole: boolean, abort: AbortController, running: boolean}

/** The check that the editor shows. It has a result once it is done. */
interface State<F extends Found> extends Attempt {
  id: string
  snapshot: Snapshot
  capture: () => Promise<Snapshot>
  title: string
  items: Item[]
  watches?: vscode.FileSystemWatcher[]
  timer?: NodeJS.Timeout
  result?: Result<F>
  seconds?: number
}
type Done<F extends Found> = State<F> & {result: Result<F>, seconds: number}

function visible(file: string) {
  const open = workspace.textDocuments.find(doc => doc.uri.scheme === 'file' && doc.fileName === file)
  if (open) return {text: open.getText(), dirty: open.isDirty}
}

// VS Code's watchers can miss a change, above all when they are new. So we also compare the files for as long as a result is shown:
// first after this many milliseconds, then at this interval, or more seldom if reading the files is slow.
const FIRST = 500, OFTEN = 3000

const toRange = (content: string, place: Place) => {
  const [from, to] = text.range(content, place)
  return new vscode.Range(...from, ...to)
}

export async function install<L extends FunctionList, R, F extends Found>(context: vscode.ExtensionContext, adapter: Adapter<L, R, F>) {
  if (!workspace.isTrusted) return
  const {id, name} = adapter
  const cwd = (context.storageUri || context.globalStorageUri).fsPath
  await fs.mkdir(cwd, {recursive: true, mode: 0o700})
  const options = (): Options => ({cwd, storage: context.globalStorageUri.fsPath, extension: context.extensionPath,
    ...Object.fromEntries(Object.keys(context.extension.packageJSON.contributes.configuration.properties)
      .map(key => [key.slice(id.length + 1), workspace.getConfiguration().get(key)]))})
  const isSource = (doc?: vscode.TextDocument): doc is vscode.TextDocument => doc?.uri.scheme === 'file' && doc.fileName.endsWith(adapter.extension)
  const setContext = (key: string, value: boolean) => commands.executeCommand('setContext', id + '.' + key, value)

  let state: State<F> | undefined, ticket = 0
  const approvals = new Approvals(context.globalState, id)
  const approvedText = documents(context, id + '-approved')
  const results = new Results(context, adapter)
  const diagnostics = vscode.languages.createDiagnosticCollection(id)
  const log = window.createOutputChannel(name)
  const status = window.createStatusBarItem(id + '.verify', vscode.StatusBarAlignment.Left, 10)
  status.name = name + ' function verification'
  const outline = new Outline(adapter, options, () => state, id => where(id))
  const subscribe = (...items: vscode.Disposable[]) => context.subscriptions.push(...items)
  const register = (key: string, f: (...args: any[]) => unknown) => subscribe(commands.registerCommand(id + '.' + key, f))

  const isDone = (now: State<F>): now is Done<F> => !!now.result
  // For a whole file, there is no one rule to read and approve.
  const rule = () => state?.result && !state.whole ? adapter.rule?.(state.result, state.id) : undefined
  const approved = () => state && !state.whole ? approvals.get(state.file, state.id) : undefined
  // One check can give many functions a verdict, and each has its own approval.
  const where = (id: string) => standing(state?.result && adapter.rule?.(state.result, id), state && approvals.get(state.file, id))

  function update() {
    const doc = window.activeTextEditor?.document, active = isSource(doc)
    const current = state && state.file === doc?.fileName ? state : undefined
    const now = standing(rule(), approved())
    setContext('active', !!state || active)
    setContext('running', !!state?.running)
    setContext('hasResult', !!state?.result)
    setContext('canApprove', !!state?.result && ['new', 'changed'].includes(now))
    setContext('hasRule', !!approved())
    outline.refresh()
    if (!active) return status.hide()
    status.command = id + (current ? '.showResults' : '.verifyFunction')
    status.text = current?.title || '$(verified) ' + name + ': Verify Function'
    status.tooltip = current ? 'Show the details for ' + current.shown : 'Verify the function at the cursor'
    status.show()
  }

  function reset(reason?: string) {
    const previous = state
    state = undefined
    previous?.abort.abort()
    previous?.watches?.forEach(watch => watch.dispose())
    clearTimeout(previous?.timer)
    diagnostics.clear()
    results.reset(reason)
    update()
  }

  function invalidate(uri: vscode.Uri) {
    if (uri.scheme !== 'file') return
    outline.forget(uri.fsPath)
    if (adapter.affectsOutline?.(uri.fsPath)) outline.clear()
    if (state && (state.file === uri.fsPath || state.snapshot?.watched.has(uri.fsPath))) reset('Source changed · verify again')
  }

  // The system can report a write late, or a write of the same text. Only other bytes make a result stale.
  async function compare(now: State<F>) {
    const same = await now.capture().then(taken => snapshots.same(now.snapshot, taken), () => false)
    if (!same && state === now) now.snapshot.watched.forEach(file => invalidate(vscode.Uri.file(file)))
  }

  function keepComparing(now: State<F>, wait: number) {
    now.timer = setTimeout(async () => {
      const start = performance.now()
      await compare(now)
      if (state === now) keepComparing(now, Math.max(OFTEN, 20 * (performance.now() - start)))
    }, wait)
  }

  const written = (uri: vscode.Uri) => state?.snapshot?.watched.has(uri.fsPath) ? compare(state) : invalidate(uri)

  function report(problems: Problem[], snapshot: Snapshot) {
    const grouped = new Map<string, vscode.Diagnostic[]>()
    for (const problem of problems) {
      const {file} = problem.place
      if (!Object.hasOwn(snapshot.files, file)) continue
      const severity = problem.severe ? vscode.DiagnosticSeverity.Error : vscode.DiagnosticSeverity.Warning
      const found = new vscode.Diagnostic(toRange(snapshot.files[file].toString(), problem.place), problem.message, severity)
      Object.assign(found, {source: name, code: problem.code})
      grouped.set(file, [...(grouped.get(file) || []), found])
    }
    diagnostics.clear()
    for (const [file, found] of grouped) diagnostics.set(vscode.Uri.file(path.join(snapshot.directory, file)), found)
  }

  // What a person has to do about the rule, with everything they need to read.
  function ruleRows(now: State<F>): Row[] {
    const current = rule(), saved = approved(), where = standing(current, saved)
    if (where === 'none') return []
    const compare = saved ? changes(saved, now.snapshot).map(({file}) =>
      ({label: 'Compare ' + file, icon: 'diff', detail: 'Approved · current', run: 'compareRule', arguments: [file]})) : []
    const forget = {label: 'Forget the approval', icon: 'trash', run: 'forgetRule'}
    if (where === 'unknown') return [{label: 'The rule you approved wasn\'t compared', icon: 'question', detail: '', children: [...compare, forget]}]
    if (where === 'removed') return [{label: 'The rule you approved is gone', icon: 'warning', children: [...compare, forget], open: true, detail: ''}]
    if (!current) return []
    if (where === 'approved') return [{label: 'Matches the rule you approved', icon: 'pass', detail: current.title, children: [...current.rows, forget]}]
    const changed = where === 'changed'
    return [{label: changed ? 'The rule you approved has changed' : 'Review the rule', icon: changed ? 'warning' : 'checklist', detail: current.title, open: true,
      children: [...current.rows, ...compare,
        {label: changed ? 'Approve the new rule' : 'Approve this rule', icon: 'thumbsup', detail: 'Report later changes', run: 'approveRule'}, ...(changed ? [forget] : [])]}]
  }

  // An approval that no longer holds is a problem at the function, even when its proof passes.
  function problems(now: Done<F>): Problem[] {
    const broken = Object.entries(now.result.functions).filter(([id, found]) => found.place && ['changed', 'removed'].includes(where(id)))
    return [...now.result.problems, ...broken.map(([id, found]) => ({place: found.place!, severe: true, code: 'approval',
      message: where(id) === 'changed' ? 'The rule for ' + id + ' is not the one you approved.' : 'The rule you approved for ' + id + ' is gone.'}))]
  }

  // The functions of the file itself. A check can also give those of others.
  const listed = (now: Done<F>) => now.items.flatMap(item => Object.hasOwn(now.result.functions, item.id) ? [{...item, found: now.result.functions[item.id]}] : [])

  function showFile(now: Done<F>, reveal: boolean) {
    const all = listed(now), {verdict, sentence} = summary(all.map(item => item.found))
    const tops = all.map(({id, found}) => headline(found, where(id)))
    const icon = verdict === 'proved' && all.some(({id}) => ['changed', 'removed', 'unknown'].includes(where(id))) ? 'warning' : verdicts[verdict].icon
    now.title = '$(' + icon + ') ' + name + ': ' + now.shown + ' · ' + sentence
    report(problems(now), now.snapshot)
    results.set([{label: now.shown, icon, detail: sentence, open: true, children: all.map(({id, shown}, i) =>
      ({label: shown, icon: tops[i].icon, detail: tops[i].sentence, run: 'showFunction', arguments: [id]}))}, ...about(now)], reveal)
    update()
    return {verdict, sentence, functions: Object.fromEntries(all.map(({id, found}) => [id, found.verdict]))}
  }

  const about = (now: Done<F>): Row[] => [
    {label: now.snapshot.dirty ? 'Unsaved snapshot' : 'Saved source', icon: 'file-code', detail: now.seconds.toFixed(1) + ' s'}, ...now.result.rows]

  function show(now: Done<F>, reveal = true) {
    const found = now.result.functions[now.id], top = headline(found, where(now.id))
    now.title = '$(' + top.icon + ') ' + name + ': ' + now.shown + ' · ' + top.sentence
    report(problems(now), now.snapshot)
    results.set([{label: now.shown, icon: top.icon, detail: found.sentence, place: found.place},
      ...ruleRows(now), ...(found.rows || []),
      ...about(now)], reveal)
    update()
  }

  async function choose(doc: vscode.TextDocument, items: Item[]) {
    const choices = items.map(item => ({label: item.shown, item, description: 'Line ' + (doc.positionAt(item.from).line + 1)}))
    return (await window.showQuickPick(choices, {title: name + ' · ' + path.basename(doc.fileName),
      placeHolder: 'Choose a function to verify', matchOnDescription: true}))?.item
  }

  async function verify(pick: boolean, uri?: vscode.Uri, version?: number, requested?: string, whole = false) {
    // A link carries its own place, since the focus can be in another group.
    const active = window.activeTextEditor
    const editor = uri && active?.document.fileName !== uri.fsPath ?
      window.visibleTextEditors.find(e => e.document.uri.toString() === uri.toString()) : active
    const doc = editor?.document
    if (!editor || !isSource(doc)) return void window.showInformationMessage('Open a local ' + adapter.extension + ' file first.')
    if (version !== undefined && version !== doc.version) return void window.showInformationMessage('The file changed. Choose a function again.')
    const mine = ++ticket, at = doc.version, selection = editor.selection
    const attempt: Attempt = {file: doc.fileName, id: requested, shown: requested || 'the file', whole, abort: new AbortController(), running: true}
    const current = () => mine === ticket && !attempt.abort.signal.aborted && doc.version === at && !doc.isClosed
    let started = performance.now()
    try {
      const {data, items} = await outline.get(doc)
      if (!current()) return
      if (!items.length) throw Error(name + ' finds no function in this file.')
      let item = whole ? items[0] : requested ? items.find(f => f.id === requested) :
        !pick && text.atSelection(items, doc.offsetAt(selection.start), doc.offsetAt(selection.end))
      if (requested && !item) throw Error('That function has changed. Verify again.')
      if (!item) {
        item = await choose(doc, items)
        started = performance.now()
      }
      if (!item || !current()) return
      const capture = async () => {
        const {directory, file, names, optional} = await adapter.capture({file: doc.fileName, outline: data})
        const taken = await snapshots.capture(directory, file, names, visible, optional)
        if (adapter.agrees && !adapter.agrees(taken, data)) {
          outline.forget(doc.fileName)  // so that the next try reads the project again
          throw Error('The files changed. Verify again.')
        }
        return taken
      }
      const snapshot = await capture()
      if (!current()) return
      reset()
      const shown = whole ? path.basename(doc.fileName) : item.shown
      const now: State<F> = Object.assign(attempt, {id: item.id, shown, items, snapshot, capture, title: '$(sync~spin) ' + name + ': Checking ' + shown})
      state = now
      now.watches = [...new Set([...snapshot.watched].map(file => path.dirname(file)))].map(folder => {
        const watch = workspace.createFileSystemWatcher(new vscode.RelativePattern(vscode.Uri.file(folder), '*'))
        for (const on of ['onDidChange', 'onDidCreate', 'onDidDelete'] as const) watch[on](written)
        return watch
      })
      update()
      results.set([{label: 'Checking ' + shown, icon: 'loading~spin'}], true)
      log.appendLine('Checking ' + snapshot.file + (whole ? '' : ' · ' + shown))
      const raw = await window.withProgress({location: vscode.ProgressLocation.Notification,
        title: name + ' · Verifying ' + shown, cancellable: true}, async (progress, token) => {
        const listener = token.onCancellationRequested(() => { if (state === attempt) reset('Verification cancelled') })
        const say = (message: string) => {
          if (state !== attempt) return
          progress.report({message})
          log.appendLine('  ' + message)
        }
        try {
          return await adapter.check({snapshot, id: item.id, options: options(), signal: attempt.abort.signal, progress: say})
        } finally { listener.dispose() }
      })
      if (state !== attempt || !current()) return
      if (!snapshots.same(snapshot, await capture())) return reset('Source changed · verify again')
      if (state !== attempt) return
      const result = checked(adapter.read(raw, snapshot, item.id), item.id)
      const found = result.functions[item.id]
      const done: Done<F> = Object.assign(now, {result, running: false, seconds: (performance.now() - started) / 1000})
      keepComparing(done, FIRST)
      if (whole) {
        const all = showFile(done, true)
        log.appendLine('  ' + all.sentence + ' · ' + done.seconds.toFixed(1) + ' s')
        return {...all, title: done.title, problems: problems(done), seconds: done.seconds}
      }
      log.appendLine('  ' + found.sentence + ' · ' + done.seconds.toFixed(1) + ' s')
      show(done)
      return {id: item.id, verdict: found.verdict, sentence: found.sentence, rule: standing(rule(), approved()),
        title: done.title, digest: rule()?.digest, problems: problems(done), facts: found.facts, seconds: done.seconds}
    } catch (thrown) {
      if (!current()) return
      const error = thrown as Failure
      log.appendLine(error.stack || String(error))
      const message = (error.message || String(error)).slice(0, 450)
      if (state && state === attempt) {
        Object.assign(state, {running: false, title: '$(question) ' + name + ': No verdict'})
        report(error.problems || [], state.snapshot)
        results.set([{label: 'No verdict', icon: 'question', detail: attempt.shown},
          ...(error.problems || []).map(p => ({label: p.message, icon: 'error', place: p.place})),
          {label: 'Show details', icon: 'output', run: 'showOutput'}], true)
        update()
      }
      window.showWarningMessage(name + ' · ' + message, 'Show details', ...(adapter.setup ? ['Check setup'] : []))
        .then(choice => choice === 'Check setup' ? commands.executeCommand(id + '.checkSetup') : choice && log.show(true))
      return {id: attempt.id, verdict: 'unknown', message, problems: error.problems || []}
    } finally {
      if (state === attempt && attempt.running) reset('Source changed · verify again')
    }
  }

  subscribe(status, diagnostics, log, outline,
    vscode.languages.registerCodeLensProvider({scheme: 'file', pattern: '**/*' + adapter.extension}, outline),
    window.onDidChangeActiveTextEditor(update),
    window.onDidChangeWindowState(now => { if (now.focused && state?.result) compare(state) }),
    workspace.onDidChangeTextDocument(e => { if (e.contentChanges.length) invalidate(e.document.uri) }),
    workspace.onDidCloseTextDocument(doc => invalidate(doc.uri)),
    workspace.onDidChangeConfiguration(e => {
      if (!e.affectsConfiguration(id)) return
      adapter.dispose?.()
      outline.clear()
      reset('Settings changed · verify again')
    }),
    {dispose: () => { state?.watches?.forEach(watch => watch.dispose()); clearTimeout(state?.timer); state?.abort.abort(); adapter.dispose?.() }})
  register('verifyFunction', (...args: [uri?: vscode.Uri, version?: number, requested?: string]) => verify(false, ...args))
  register('selectFunction', () => verify(true))
  register('verifyFile', () => verify(false, undefined, undefined, undefined, true))
  // From the list of a whole file to one function, with its rule and its reasons.
  register('showFunction', async (key: string) => {
    const now = state, item = now?.items.find(item => item.id === key)
    if (!now || !isDone(now) || !item || !Object.hasOwn(now.result.functions, key)) return
    Object.assign(now, {id: key, shown: item.shown, whole: false})
    show(now)
    const {place} = now.result.functions[key]
    if (place) await commands.executeCommand(id + '.goToSource', place)
    return now.title
  })
  register('checkSetup', async () => {
    if (!adapter.setup) return
    if (state?.running) return void window.showInformationMessage('Wait until the verification ends, or cancel it first.')
    reset()
    const abort = new AbortController()
    try {
      const rows = await window.withProgress({location: vscode.ProgressLocation.Notification, title: name + ' · Checking the setup', cancellable: true}, (progress, token) => {
        token.onCancellationRequested(() => abort.abort())
        return adapter.setup!({options: options(), signal: abort.signal, progress: message => { progress.report({message}); log.appendLine('  ' + message) }})
      })
      if (!state) results.set([{label: name + ' is ready', icon: 'pass', open: true, children: rows}], true)
      window.showInformationMessage(name + ' is ready.', ...(adapter.example ? ['Open an example'] : []))
        .then(choice => { if (choice) commands.executeCommand(id + '.openExample') })
      return {ready: true, rows}
    } catch (thrown) {
      if (abort.signal.aborted) return
      const message = (thrown as Failure).message.slice(0, 450)
      log.appendLine(message)
      if (!state) results.set([{label: name + ' isn\'t ready', icon: 'error', detail: message, tooltip: message}, {label: 'Check again', icon: 'refresh', run: 'checkSetup'}], true)
      window.showWarningMessage(name + ' · ' + message, 'Show details').then(choice => { if (choice) log.show(true) })
      return {ready: false, message}
    }
  })
  // A copy that the person can change. It stays as they left it.
  register('openExample', async () => {
    if (!adapter.example) return
    const folder = path.join(context.globalStorageUri.fsPath, 'example'), target = path.join(folder, path.basename(adapter.example))
    await fs.mkdir(folder, {recursive: true})
    await fs.copyFile(path.join(context.extensionPath, adapter.example), target, constants.COPYFILE_EXCL)
      .catch((error: Failure) => { if (error.code !== 'EEXIST') throw error })
    await window.showTextDocument(await workspace.openTextDocument(target))
    return target
  })
  register('approveRule', async () => {
    const now = state, current = rule()
    if (!now || !current || !['new', 'changed'].includes(standing(current, approved()))) return
    await approvals.approve(now.file, now.id, current, now.snapshot)
    if (now === state && isDone(now)) show(now)
    return current.digest
  })
  register('forgetRule', async () => {
    const now = state
    if (!now) return
    await approvals.forget(now.file, now.id)
    if (now === state && isDone(now)) show(now)
  })
  // Writes the approvals of the functions in this file for a build to check. Nothing here ever reads them back.
  register('exportApprovals', async (target?: vscode.Uri) => {
    const now = state
    if (!now?.result) return
    const source = vscode.Uri.file(now.file)
    const root = workspace.getWorkspaceFolder(source)?.uri || vscode.Uri.file(path.dirname(now.file))
    target ||= await window.showSaveDialog({title: name + ' · Export approved rules', filters: {JSON: ['json']},
      defaultUri: vscode.Uri.joinPath(root, id + '-approvals.json')})
    if (!target || now !== state) return
    const before = await fs.readFile(target.fsPath, 'utf8').catch((error: Failure) => {
      if (error.code !== 'ENOENT') throw error
      return undefined
    })
    const file = path.relative(path.dirname(target.fsPath), now.file).split(path.sep).join('/')
    const all = Object.fromEntries(Object.keys(now.result.functions).map(key => [key, approvals.get(now.file, key)]))
    await fs.writeFile(target.fsPath, exported(id, before, file, all))
    window.setStatusBarMessage(name + ' · Exported the approved rules', 3000)
    return target
  })
  register('compareRule', async (file: string) => {
    const now = state, saved = approved()
    const change = now && saved && changes(saved, now.snapshot).find(c => c.file === file)
    if (!change) return
    await commands.executeCommand('vscode.diff', approvedText('approved/' + file, change.before),
      approvedText('current/' + file, change.after), 'Approved rule · ' + file, {preview: true})
    return change
  })
  register('goToSource', async (place: Place) => {
    const snapshot = state?.snapshot
    if (!snapshot || !Object.hasOwn(snapshot.files, place.file)) return
    const doc = await workspace.openTextDocument(vscode.Uri.file(path.join(snapshot.directory, place.file)))
    if (snapshot === state?.snapshot) await window.showTextDocument(doc, {selection: toRange(doc.getText(), place)})
  })
  register('showOutput', () => log.show(true))
  register('showResults', () => commands.executeCommand(id + '.results.focus'))
  register('cancel', () => {
    ticket++
    if (state?.running) reset('Verification cancelled')
  })
  // An adapter's own commands get the current result. They can drop it, and never change it.
  adapter.commands?.({context, reset, register, options, log, window, current: () => state?.result && {id: state.id, result: state.result, snapshot: state.snapshot}})
  update()
}

