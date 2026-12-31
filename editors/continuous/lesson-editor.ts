import fs from 'node:fs/promises'
import os from 'node:os'
import path from 'node:path'
import * as vscode from 'vscode'
import {changed, command, contextKey, editRange, ids, lessons, steps, walkthrough} from './lessons.ts'
import type {Id, Lesson, Step} from './lessons.ts'
import {bundled, check, prepare, reserved} from './lesson-run.ts'
import type {Result, Session} from './lesson-run.ts'
import {panel} from './lesson-panel.ts'
import {bloodInstallCommand, sections, setup} from './lesson-setup.ts'
import type {Section} from './lesson-setup.ts'

type Exercise = {
  session: Session, document: vscode.TextDocument, view: vscode.WebviewPanel, done: number
  busy?: string, result?: Result, error?: string, editing?: boolean
}

const temp = () => fs.mkdtemp(path.join(os.tmpdir(), 'rox-lessons-'))
const next = (id: Id) => lessons[ids[(ids.indexOf(id) + 1) % ids.length]]
const errorText = (e: unknown) => (e instanceof Error ? e.message : String(e)).replaceAll(os.homedir(), '~')

function range(doc: vscode.TextDocument, fragment: string) {
  const {start, end} = editRange(doc.getText(), fragment)
  return new vscode.Range(doc.positionAt(start), doc.positionAt(end))
}

// The open document is a draft. Saving it never changes the bundled or staged project.
async function draft(s: Session) {
  const file = path.join(s.dir, 'draft', s.lesson.file)
  await fs.mkdir(path.dirname(file), {recursive: true})
  await fs.writeFile(file, s.original, {flag: 'wx'})
  return vscode.workspace.openTextDocument(vscode.Uri.file(file))
}

function expected(x: Exercise) {
  const {lesson, original} = x.session
  return x.done === 3 || x.done === 4 ? changed(lesson, original) : original
}

function draw(x: Exercise) {
  const {lesson} = x.session
  const blocked = x.document.isClosed ? 'The source tab closed. Open the lesson again for a new copy.'
    : x.document.getText() !== expected(x) ? 'Undo your extra changes to continue. Rox will keep this copy as you left it.' : undefined
  x.view.webview.html = panel(lesson, {...x, blocked, next: next(lesson.id).language})
}

function source(x: Exercise) {
  return vscode.window.showTextDocument(x.document, {viewColumn: vscode.ViewColumn.One, preview: false})
}

export function activateLessons(context: vscode.ExtensionContext) {
  const {window, commands, workspace} = vscode
  const root = context.extensionPath
  const configured = () => bundled(root, {
    blood: workspace.getConfiguration('box').get('blood'),
    clang: workspace.getConfiguration('lox').get('clang'),
    libclang: workspace.getConfiguration('lox').get('libclang')
  })
  const examples = path.join(root, 'lessons/examples')
  const marks = vscode.languages.createDiagnosticCollection('Rox lessons')
  let current: Exercise | undefined, running: AbortController | undefined, locked = false
  function close(x: Exercise) {
    if (current !== x) return
    current = undefined
    running?.abort()
    marks.clear()
  }
  function register(name: string, action: () => Promise<unknown>) {
    context.subscriptions.push(commands.registerCommand(name, async () => {
      if (!workspace.isTrusted) return window.showWarningMessage('Open these examples in a trusted window.')
      if (locked) return
      locked = true
      try { return await action() }
      catch (e) { await window.showErrorMessage('Rox lessons · ' + errorText(e)) }
      finally { locked = false }
    }))
  }
  const tick = async (x: Exercise, step: Step) => {
    if (x !== current) return
    x.done = steps.indexOf(step) + 1
    await commands.executeCommand('setContext', contextKey(x.session.lesson.id, step), true)
    if (x === current) draw(x)
  }

  async function open(l: Lesson) {
    const session = await prepare(l, examples, await temp())
    const document = await draft(session)
    await window.showTextDocument(document, {preview: false, viewColumn: vscode.ViewColumn.One})
    current?.view.dispose()
    const view = window.createWebviewPanel('roxLesson', 'Rox · ' + l.language,
      {viewColumn: vscode.ViewColumn.Two, preserveFocus: true}, {enableScripts: true, localResourceRoots: []})
    const x: Exercise = {session, document, view, done: 0}
    current = x
    view.onDidDispose(() => close(x))
    view.webview.onDidReceiveMessage(async message => {
      if (current !== x || typeof message?.action !== 'string') return
      const {action} = message
      if (action === 'cancel') return running?.abort()
      if (locked) return
      if (action === 'source') {
        if (document.isClosed) return commands.executeCommand(command(l.id, 'open'))
        return source(x)
      }
      if (action === steps.at(x.done)) return commands.executeCommand(command(l.id, action))
      if (x.done !== steps.length) return
      if (action === 'again') return commands.executeCommand(command(l.id, 'open'))
      if (action === 'next') return commands.executeCommand(command(next(l.id).id, 'open'))
      if (action === 'reserved' && l.id === 'blood') return commands.executeCommand('rox.lesson.blood.reserved')
    })
    await tick(x, 'open')
    return l.id
  }

  async function advance(l: Lesson, step: Step | 'reserved') {
    if (step === 'open') return open(l)
    const x = current
    if (!x || x.session.lesson !== l || x.document.isClosed) {
      void window.showInformationMessage('Open the ' + l.language + ' example first.')
      return
    }
    const doc = x.document
    x.view.reveal(vscode.ViewColumn.Two, true)
    const editor = await source(x)
    if (current !== x || !workspace.isTrusted) return
    if (step === 'reserved' ? (l.id !== 'blood' || x.done !== steps.length) : step !== steps.at(x.done)) {
      void window.showInformationMessage('Follow the next step in the Rox lesson panel.')
      return
    }
    if (expected(x) !== doc.getText()) return draw(x)
    x.error = undefined
    x.result = undefined
    marks.clear()
    try {
      if (step === 'change' || step === 'repair') {
        const [from, to] = step === 'change' ? l.edit : [l.edit[1], l.edit[0]]
        const location = range(doc, from)
        x.editing = true
        const applied = await editor.edit(edit => edit.replace(location, to))
        const expect = step === 'change' ? changed(l, x.session.original) : x.session.original
        if (current !== x) return
        if (!applied || doc.getText() !== expect) throw Error('The source changed. Undo extra edits before trying again.')
        const show = range(doc, to)
        editor.selection = new vscode.Selection(show.start, show.end)
        editor.revealRange(show, vscode.TextEditorRevealType.InCenterIfOutsideViewport)
        await tick(x, step)
        return step
      }
      const controller = new AbortController()
      running = controller
      const version = doc.version
      const valid = () => current === x && !doc.isClosed && doc.version === version && workspace.isTrusted
      const progress = (message: string) => {
        if (!valid()) return
        x.busy = message
        draw(x)
      }
      progress('Preparing ' + l.engine)
      const signal = AbortSignal.any([controller.signal, AbortSignal.timeout(900_000)])
      const programs = configured()
      const answer = step === 'reserved' ? await reserved(x.session, programs, signal)
        : await check(x.session, programs, step, doc.getText(), signal, progress)
      signal.throwIfAborted()
      if (!valid()) return
      x.result = answer
      x.busy = undefined
      if (step === 'witness') {
        const location = range(doc, l.id === 'rust' ? l.line : l.edit[1])
        const d = new vscode.Diagnostic(location, answer.heading + ' · ' + answer.explanation, vscode.DiagnosticSeverity.Error)
        d.source = l.engine
        marks.set(doc.uri, [d])
        editor.selection = new vscode.Selection(location.start, location.start)
        editor.revealRange(location, vscode.TextEditorRevealType.InCenterIfOutsideViewport)
      }
      if (step !== 'reserved') await tick(x, step)
      return answer
    } catch (error) {
      if (current === x) x.error = running?.signal.aborted ? 'Check canceled. Try again when ready.' : errorText(error)
    } finally {
      running = undefined
      x.busy = undefined
      x.editing = false
      if (x === current) draw(x)
    }
  }

  for (const id of ids) for (const step of steps) register(command(id, step), () => advance(lessons[id], step))
  register('rox.lesson.blood.reserved', () => advance(lessons.blood, 'reserved'))
  register('rox.openLessons', async () => {
    const item = await window.showQuickPick(ids.map(id => ({id, label: lessons[id].language + ' · ' + lessons[id].title, detail: lessons[id].question})),
      {title: 'Rox · Choose a lesson', placeHolder: 'Open a walkthrough in VS Code', ignoreFocusOut: true})
    if (item) return commands.executeCommand('workbench.action.openWalkthrough', context.extension.id + '#' + walkthrough(item.id))
  })
  async function installation(section?: Section) {
    const guide = vscode.Uri.joinPath(context.extensionUri, 'INSTALL.md')
    const heading = section ? sections[section] : 'Install the four toolchains'
    const fragment = heading.toLowerCase().replaceAll('+', '').replaceAll(' ', '-')
    try {
      await commands.executeCommand('markdown.showPreview', guide.with({fragment}))
    } catch {
      // VS Code also works with its built-in Markdown extension disabled.
      const doc = await workspace.openTextDocument(guide)
      const line = doc.getText().split('\n').indexOf('## ' + heading)
      const start = new vscode.Position(Math.max(0, line), 0)
      await window.showTextDocument(doc, {selection: new vscode.Range(start, start)})
    }
  }
  register('rox.lessonInstallation', () => installation())
  register('rox.bloodInstallCommand', async () => {
    if (process.platform !== 'darwin' || process.arch !== 'x64') return installation('blood')
    const line = bloodInstallCommand(configured().installer)
    const copy = 'Copy Command'
    const open = 'Read Instructions'
    const picked = await window.showInformationMessage('Prepare Blood 0.0.25 on an Intel Mac', {
      modal: true, detail: 'After downloading the archive, run this command in Terminal. Docker may download Debian and Clang.\n\n' + line
    }, copy, open)
    if (picked === copy) await vscode.env.clipboard.writeText(line)
    if (picked === open) await installation('blood')
  })
  register('rox.checkLessonSetup', async () => {
    const issues = await window.withProgress({location: vscode.ProgressLocation.Notification, title: 'Rox · Checking local lesson tools'}, () => setup(configured()))
    const choices = ids.map(id => ({
      id, label: lessons[id].language,
      description: issues[id].length ? 'Setup needed' : 'Open walkthrough',
      detail: issues[id].map(issue => issue.message).join(' ') || lessons[id].title
    }))
    const choice = await window.showQuickPick(choices, {
      title: 'Rox · Lesson setup', placeHolder: 'Choose a language for setup instructions or its walkthrough', ignoreFocusOut: true
    })
    if (choice) {
      const missing = issues[choice.id]
      const targets = [...new Set(missing.map(issue => issue.section))]
      if (!missing.length) await commands.executeCommand('workbench.action.openWalkthrough', context.extension.id + '#' + walkthrough(choice.id))
      else if (targets.length === 1) await installation(targets[0])
      else {
        const link = await window.showQuickPick(targets.map(section => ({
          section, label: sections[section], detail: missing.filter(issue => issue.section === section).map(issue => issue.message).join(' ')
        })), {title: choice.label + ' · Installation instructions', placeHolder: 'Choose what to set up first'})
        if (link) await installation(link.section)
      }
    }
    return Object.fromEntries(ids.map(id => [id, issues[id].map(issue => issue.message)]))
  })
  register('rox.showLessonExamples', async () => {
    const parent = await temp()
    const layout = () => ({groups: [{}, {}]})
    await commands.executeCommand('vscode.setEditorLayout', {orientation: 0, groups: [layout(), layout()]})
    for (const [i, id] of ids.entries()) {
      const doc = await draft(await prepare(lessons[id], examples, parent))
      await window.showTextDocument(doc, {viewColumn: i + 1, preview: false})
    }
  })
  context.subscriptions.push(marks, workspace.onDidChangeTextDocument(event => {
    const x = current
    if (!x || event.document !== x.document || !event.contentChanges.length) return
    marks.clear()
    running?.abort()
    x.error = x.result = undefined
    if (x.editing) return
    const {lesson, original} = x.session
    const text = event.document.getText()
    if (!locked && x.done === 2 && text === changed(lesson, original)) void tick(x, 'change')
    else if (!locked && x.done === 4 && text === original) void tick(x, 'repair')
    else {
      // An undo must never leave a result attached to a different input.
      if (x.done === 3 && text === original) x.done = 2
      if (x.done >= 5 && text === changed(lesson, original)) x.done = 3
      draw(x)
    }
  }), workspace.onDidCloseTextDocument(doc => {
    if (current?.document === doc) current.view.dispose()
  }), {dispose() { running?.abort(); current?.view.dispose() }})
}
