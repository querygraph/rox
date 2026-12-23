'use strict'

// Everything about verifying in an editor that isn't about one language. An adapter supplies the rest.
// COMMON.md lists its parts, and test/adapter.js in this folder is the smallest one.
const vscode = require('vscode')
const path = require('node:path')
const fs = require('node:fs/promises')
const {performance} = require('node:perf_hooks')
const text = require('./text')
const snapshots = require('./snapshots')
const {Approvals, standing, changes, exported} = require('./approvals')
const {Outline} = require('./outline')
const {Results} = require('./view')
const {documents} = require('./documents')
const {checked, headline} = require('./verdicts')

const {window, workspace, commands} = vscode

function visible(file) {
  const open = workspace.textDocuments.find(doc => doc.uri.scheme === 'file' && doc.fileName === file)
  if (open) return {text: open.getText(), dirty: open.isDirty}
}

// VS Code's watchers can miss a change, above all when they are new. So we also compare the files for as long as a result is shown:
// first after this many milliseconds, then at this interval, or more seldom if reading the files is slow.
const FIRST = 500, OFTEN = 3000

const toRange = (content, place) => {
  const [from, to] = text.range(content, place)
  return new vscode.Range(...from, ...to)
}

async function install(context, adapter) {
  if (!workspace.isTrusted) return
  const {id, name} = adapter
  const cwd = (context.storageUri || context.globalStorageUri).fsPath
  await fs.mkdir(cwd, {recursive: true, mode: 0o700})
  const options = () => ({cwd, storage: context.globalStorageUri.fsPath, extension: context.extensionPath,
    ...Object.fromEntries(Object.keys(context.extension.packageJSON.contributes.configuration.properties)
      .map(key => [key.slice(id.length + 1), workspace.getConfiguration().get(key)]))})
  const isSource = doc => doc?.uri.scheme === 'file' && doc.fileName.endsWith(adapter.extension)
  const setContext = (key, value) => commands.executeCommand('setContext', id + '.' + key, value)

  let state, ticket = 0
  const approvals = new Approvals(context.globalState, id)
  const approvedText = documents(context, id + '-approved')
  const results = new Results(context, adapter)
  const diagnostics = vscode.languages.createDiagnosticCollection(id)
  const log = window.createOutputChannel(name)
  const status = window.createStatusBarItem(id + '.verify', vscode.StatusBarAlignment.Left, 10)
  status.name = name + ' function verification'
  const outline = new Outline(adapter, options, () => state, id => where(id))
  const subscribe = (...items) => context.subscriptions.push(...items)
  const register = (key, f) => subscribe(commands.registerCommand(id + '.' + key, f))

  const rule = () => state?.result && adapter.rule?.(state.result, state.id)
  const approved = () => state && approvals.get(state.file, state.id)
  // One check can give many functions a verdict, and each has its own approval.
  const where = id => standing(state?.result && adapter.rule?.(state.result, id), state && approvals.get(state.file, id))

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

  function reset(reason) {
    const previous = state
    state = undefined
    previous?.abort.abort()
    previous?.watches?.forEach(watch => watch.dispose())
    clearTimeout(previous?.timer)
    diagnostics.clear()
    results.reset(reason)
    update()
  }

  function invalidate(uri) {
    if (uri.scheme !== 'file') return
    outline.forget(uri.fsPath)
    if (adapter.affectsOutline?.(uri.fsPath)) outline.clear()
    if (state && (state.file === uri.fsPath || state.snapshot?.watched.has(uri.fsPath))) reset('Source changed · verify again')
  }

  // The system can report a write late, or a write of the same text. Only other bytes make a result stale.
  async function compare(now) {
    const same = await now.capture().then(taken => snapshots.same(now.snapshot, taken), () => false)
    if (!same && state === now) now.snapshot.watched.forEach(file => invalidate(vscode.Uri.file(file)))
  }

  function keepComparing(now, wait) {
    now.timer = setTimeout(async () => {
      const start = performance.now()
      await compare(now)
      if (state === now) keepComparing(now, Math.max(OFTEN, 20 * (performance.now() - start)))
    }, wait)
  }

  const written = uri => state?.snapshot?.watched.has(uri.fsPath) ? compare(state) : invalidate(uri)

  function report(problems, snapshot) {
    const grouped = new Map()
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
  function ruleRows(now) {
    const current = rule(), saved = approved(), where = standing(current, saved)
    if (where === 'none') return []
    const compare = saved ? changes(saved, now.snapshot).map(({file}) =>
      ({label: 'Compare ' + file, icon: 'diff', detail: 'Approved · current', run: 'compareRule', arguments: [file]})) : []
    const forget = {label: 'Forget the approval', icon: 'trash', run: 'forgetRule'}
    if (where === 'unknown') return [{label: 'The rule you approved wasn\'t compared', icon: 'question', detail: '', children: [...compare, forget]}]
    if (where === 'removed') return [{label: 'The rule you approved is gone', icon: 'warning', children: [...compare, forget], open: true, detail: ''}]
    if (where === 'approved') return [{label: 'Matches the rule you approved', icon: 'pass', detail: current.title, children: [...current.rows, forget]}]
    const changed = where === 'changed'
    return [{label: changed ? 'The rule you approved has changed' : 'Review the rule', icon: changed ? 'warning' : 'checklist', detail: current.title, open: true,
      children: [...current.rows, ...compare,
        {label: changed ? 'Approve the new rule' : 'Approve this rule', icon: 'thumbsup', detail: 'Report later changes', run: 'approveRule'}, ...(changed ? [forget] : [])]}]
  }

  // An approval that no longer holds is a problem at the function, even when its proof passes.
  function problems(now) {
    const broken = Object.entries(now.result.functions).filter(([id, found]) => found.place && ['changed', 'removed'].includes(where(id)))
    return [...now.result.problems, ...broken.map(([id, found]) => ({place: found.place, severe: true, code: 'approval',
      message: where(id) === 'changed' ? 'The rule for ' + id + ' is not the one you approved.' : 'The rule you approved for ' + id + ' is gone.'}))]
  }

  function show(now, reveal = true) {
    const found = now.result.functions[now.id], top = headline(found, where(now.id))
    now.title = '$(' + top.icon + ') ' + name + ': ' + now.shown + ' · ' + top.sentence
    report(problems(now), now.snapshot)
    results.set([{label: now.shown, icon: top.icon, detail: found.sentence, place: found.place},
      ...ruleRows(now), ...(found.rows || []),
      {label: now.snapshot.dirty ? 'Unsaved snapshot' : 'Saved source', icon: 'file-code', detail: now.seconds.toFixed(1) + ' s'},
      ...now.result.rows], reveal)
    update()
  }

  async function choose(doc, items) {
    const choices = items.map(item => ({label: item.shown, item, description: 'Line ' + (doc.positionAt(item.from).line + 1)}))
    return (await window.showQuickPick(choices, {title: name + ' · ' + path.basename(doc.fileName),
      placeHolder: 'Choose a function to verify', matchOnDescription: true}))?.item
  }

  async function verify(pick, uri, version, requested) {
    // A link carries its own place, since the focus can be in another group.
    const active = window.activeTextEditor
    const editor = uri && active?.document.fileName !== uri.fsPath ?
      window.visibleTextEditors.find(e => e.document.uri.toString() === uri.toString()) : active
    const doc = editor?.document
    if (!isSource(doc)) return void window.showInformationMessage('Open a local ' + adapter.extension + ' file first.')
    if (version !== undefined && version !== doc.version) return void window.showInformationMessage('The file changed. Choose a function again.')
    const mine = ++ticket, at = doc.version, selection = editor.selection
    const attempt = {file: doc.fileName, id: requested, shown: requested || 'the file', abort: new AbortController(), running: true}
    const current = () => mine === ticket && !attempt.abort.signal.aborted && doc.version === at && !doc.isClosed
    let started = performance.now()
    try {
      const {data, items} = await outline.get(doc)
      if (!current()) return
      if (!items.length) throw Error(name + ' finds no function in this file.')
      let item = requested ? items.find(f => f.id === requested) :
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
      state = Object.assign(attempt, {id: item.id, shown: item.shown, snapshot, capture, title: '$(sync~spin) ' + name + ': Checking ' + item.shown})
      attempt.watches = [...new Set([...snapshot.watched].map(file => path.dirname(file)))].map(folder => {
        const watch = workspace.createFileSystemWatcher(new vscode.RelativePattern(vscode.Uri.file(folder), '*'))
        for (const on of ['onDidChange', 'onDidCreate', 'onDidDelete']) watch[on](written)
        return watch
      })
      update()
      results.set([{label: 'Checking ' + item.shown, icon: 'loading~spin'}], true)
      log.appendLine('Checking ' + snapshot.file + ' · ' + item.shown)
      const raw = await window.withProgress({location: vscode.ProgressLocation.Notification,
        title: name + ' · Verifying ' + item.shown, cancellable: true}, async (progress, token) => {
        const listener = token.onCancellationRequested(() => { if (state === attempt) reset('Verification cancelled') })
        const say = message => {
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
      Object.assign(attempt, {result, running: false, seconds: (performance.now() - started) / 1000})
      log.appendLine('  ' + found.sentence + ' · ' + attempt.seconds.toFixed(1) + ' s')
      keepComparing(attempt, FIRST)
      show(attempt)
      return {id: item.id, verdict: found.verdict, sentence: found.sentence, rule: standing(rule(), approved()),
        title: attempt.title, digest: rule()?.digest, problems: problems(attempt), facts: found.facts, seconds: attempt.seconds}
    } catch (error) {
      if (!current()) return
      log.appendLine(error.stack || String(error))
      const message = (error.message || String(error)).slice(0, 450)
      if (state === attempt) {
        Object.assign(attempt, {running: false, title: '$(question) ' + name + ': No verdict'})
        report(error.problems || [], attempt.snapshot)
        results.set([{label: 'No verdict', icon: 'question', detail: attempt.shown},
          ...(error.problems || []).map(p => ({label: p.message, icon: 'error', place: p.place})),
          {label: 'Show details', icon: 'output', run: 'showOutput'}], true)
        update()
      }
      window.showWarningMessage(name + ' · ' + message, 'Show details').then(choice => { if (choice) log.show(true) })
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
  register('verifyFunction', (...args) => verify(false, ...args))
  register('selectFunction', () => verify(true))
  register('approveRule', async () => {
    const now = state, current = rule()
    if (!current || !['new', 'changed'].includes(standing(current, approved()))) return
    await approvals.approve(now.file, now.id, current, now.snapshot)
    if (now === state) show(now)
    return current.digest
  })
  register('forgetRule', async () => {
    const now = state
    if (!now) return
    await approvals.forget(now.file, now.id)
    if (now === state && now.result) show(now)
  })
  // Writes the approvals of the functions in this file for a build to check. Nothing here ever reads them back.
  register('exportApprovals', async target => {
    const now = state
    if (!now?.result) return
    const source = vscode.Uri.file(now.file)
    const root = workspace.getWorkspaceFolder(source)?.uri || vscode.Uri.file(path.dirname(now.file))
    target ||= await window.showSaveDialog({title: name + ' · Export approved rules', filters: {JSON: ['json']},
      defaultUri: vscode.Uri.joinPath(root, id + '-approvals.json')})
    if (!target || now !== state) return
    const before = await fs.readFile(target.fsPath, 'utf8').catch(error => { if (error.code !== 'ENOENT') throw error })
    const file = path.relative(path.dirname(target.fsPath), now.file).split(path.sep).join('/')
    const all = Object.fromEntries(Object.keys(now.result.functions).map(key => [key, approvals.get(now.file, key)]))
    await fs.writeFile(target.fsPath, exported(id, before, file, all))
    window.setStatusBarMessage(name + ' · Exported the approved rules', 3000)
    return target
  })
  register('compareRule', async file => {
    const saved = state?.snapshot && approved()
    const change = saved && changes(saved, state.snapshot).find(c => c.file === file)
    if (!change) return
    await commands.executeCommand('vscode.diff', approvedText('approved/' + file, change.before),
      approvedText('current/' + file, change.after), 'Approved rule · ' + file, {preview: true})
    return change
  })
  register('goToSource', async place => {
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

module.exports = {install}
