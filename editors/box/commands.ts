import * as vscode from 'vscode'
import fs from 'node:fs/promises'
import path from 'node:path'
import {documents} from './core/documents.ts'
import {hash} from './core/text.ts'
import {run} from './core/process.ts'
import type {Tool} from './core/process.ts'
import type {Options, Tools} from './core/types.ts'
import type {Judged} from './report.ts'
import {argumentsFor, artifact, evidence, summary} from './antt.ts'
import type {Companion, Proof, Selection} from './antt.ts'

const {workspace, window, Uri} = vscode
const stale = () => Error('The selection or an input changed. Save the package, select the function and prove again.')
const examples = ['words/package.blood', 'words/words.blood', 'bridge/Spec.antt', 'bridge/Proof.antt', 'bridge/under.cpp']
const dirty = (file: string) => workspace.textDocuments.some(d => d.uri.scheme === 'file' && d.fileName === file && d.isDirty)

function withCompilers(tool: Tool, extension: string, bridge: boolean) {
  const {env} = tool
  const image = path.join(extension, '../vox/tool/vox-antt-linux-amd64.tar.gz')
  if (!env.BOX_ANTT_ARCHIVE && !env.BOX_ANTT_IMAGE) env.BOX_ANTT_ARCHIVE = image
  if (!bridge) return tool
  const bin = path.join(extension, '../lox/tool/bin')
  for (const [setting, key, file] of [['executable','LOX','lox'], ['ftlc','FTLC','ftlc'], ['clang','CLANGXX',''], ['libclang','LIBCLANG_PATH','']]) {
    const value = workspace.getConfiguration('lox').get<string>(setting)
    if (value && (typeof value !== 'string' || !path.isAbsolute(value))) throw Error('Set lox.' + setting + ' to an absolute path.')
    if (value) env[key] = value
    else if (file && !env[key]) env[key] = path.join(bin, file)
  }
  return tool
}

async function chooseFile(title: string, extensions: string[]) {
  const selected = await window.showOpenDialog({title, canSelectMany: false, filters: {Source: extensions}})
  if (!selected?.length) return
  if (selected[0].scheme !== 'file') throw Error('Choose a local source file.')
  return selected[0].fsPath
}

async function chooseCompanion(bridge: boolean): Promise<Companion | undefined> {
  const spec = await chooseFile('Choose Spec.antt', ['antt'])
  if (!spec) return
  const option = await window.showQuickPick(['Choose Proof.antt', 'Try definitional equality'], {title: 'How should Box prove the specification?'})
  if (!option) return
  const proof = option.startsWith('Choose') ? await chooseFile('Choose Proof.antt', ['antt']) : undefined
  if (option.startsWith('Choose') && !proof) return
  if (!bridge) return {spec, proof}
  const file = await chooseFile('Choose the C++ translation unit', ['cpp', 'cc', 'cxx', 'C', 'hpp', 'hh', 'hxx', 'h'])
  if (!file) return
  const symbol = (await window.showInputBox({title: 'Which C++ function should Lox extract?', placeHolder: 'FK::under'}))?.trim()
  if (symbol) return {spec, proof, cpp: {file, symbol}}
}

export function handlers(tools: Tools<Judged>, command: (options: Options, args: string[]) => Tool, list: (dir: string) => string[]) {
  const document = documents(tools.context, 'box-evidence')
  const show = async (name: string, text: string) => window.showTextDocument(await workspace.openTextDocument(document(name, text)),
    {viewColumn: vscode.ViewColumn.Beside, preserveFocus: true, preview: true})
  let last: {proof: Proof, selected: Selection} | undefined
  let running: AbortController | undefined
  const clear = async () => {
    const old = last
    last = undefined
    if (old) await fs.rm(path.dirname(old.proof.directory), {recursive: true, force: true})
  }
  tools.context.subscriptions.push({dispose: () => {running?.abort(); void clear().catch(() => {})}})

  async function current(selected: Selection, proof?: Proof) {
    const {id, snapshot} = selected
    const state = tools.current()
    if (!workspace.isTrusted || snapshot.dirty || state?.id !== id || state.snapshot !== snapshot) throw stale()
    const names = list(snapshot.directory)
    if (names.length !== Object.keys(snapshot.files).length) throw stale()
    for (const name of names) {
      const file = path.join(snapshot.directory, name)
      if (!Object.hasOwn(snapshot.files, name) || dirty(file) || !(await fs.readFile(file)).equals(snapshot.files[name])) throw stale()
    }
    for (const [file, digest] of proof?.inputs || []) {
      if (dirty(file) || hash(await fs.readFile(file)) !== digest) throw stale()
    }
    if (tools.current()?.snapshot !== snapshot || tools.current()?.id !== id) throw stale()
  }

  async function saved() {
    if (!last || running) throw Error('Prove a Blood function with AnTT first.')
    const value = last
    await current(value.selected, value.proof)
    if (last !== value) throw stale()
    return value
  }

  async function prove(extra?: Companion, replay?: NonNullable<typeof last>) {
    if (!workspace.isTrusted || running) throw Error('A proof needs a trusted workspace and an idle Box.')
    const control = new AbortController()
    running = control
    let temp: string | undefined
    try {
      let selected = replay?.selected
      if (!selected) {
        await clear()
        const source = window.activeTextEditor?.document
        if (source?.uri.scheme !== 'file' || !source.fileName.endsWith('.blood') || source.isDirty) throw Error('Select a function in a saved Blood file.')
        const response = await vscode.commands.executeCommand<{id: string} | undefined>('box.verifyFunction')
        const state = tools.current()
        if (!response) return
        if (!state || state.id !== response.id || source.fileName !== path.join(state.snapshot.directory, state.snapshot.file)) throw stale()
        selected = {id: state.id, snapshot: state.snapshot}
      }
      await current(selected, replay?.proof)
      const companions = [extra?.spec, extra?.proof, extra?.cpp?.file].filter((s): s is string => !!s)
      if (companions.some(dirty)) throw Error('Save the specification, proof and C++ input first.')
      const options = tools.options()
      if (!replay) temp = await fs.mkdtemp(path.join(options.cwd, 'box-antt-'))
      const folder = replay?.proof.directory ?? path.join(temp!, 'proof')
      const args = argumentsFor(selected, folder, !!replay, extra)
      const title = 'Box · ' + (replay ? 'Replaying ' : 'Proving ') + selected.id + (extra?.cpp ? ' with Lox' : '')
      const result = await window.withProgress({location: vscode.ProgressLocation.Notification, title, cancellable: true}, async (_, token) => {
        const sub = token.onCancellationRequested(() => control.abort())
        try { return await run(withCompilers(command(options, args), options.extension, !!extra?.cpp), '', control.signal) }
        finally { sub.dispose() }
      })
      control.signal.throwIfAborted()
      const proof = await evidence(result, selected, folder, extra)
      await current(selected, proof)
      control.signal.throwIfAborted()
      last = {proof, selected}
      temp = undefined
      const text = summary(proof)
      tools.log.appendLine(text)
      await show(selected.id + (replay ? ' · replay.txt' : ' · proof.txt'), text)
      return {id: selected.id, verdict: proof.row.verdict, questions: proof.row.asked, reasons: proof.row.why, replayed: !!replay}
    } catch (error) {
      if (replay) await clear()
      if (!control.signal.aborted) throw error
    } finally {
      running = undefined
      if (temp) await fs.rm(temp, {recursive: true, force: true})
    }
  }

  async function example() {
    const options = tools.options()
    await fs.mkdir(options.storage, {recursive: true, mode: 0o700})
    const dir = await fs.mkdtemp(path.join(options.storage, 'Box example '))
    for (const name of examples) {
      await fs.mkdir(path.dirname(path.join(dir, name)), {recursive: true})
      await fs.copyFile(path.join(options.extension, 'example', name), path.join(dir, name))
    }
    const file = path.join(dir, 'words/words.blood')
    const editor = await window.showTextDocument(Uri.file(file), {preview: false})
    const where = editor.document.positionAt(editor.document.getText().indexOf('fn pair'))
    editor.selection = new vscode.Selection(where, where)
    return dir
  }

  return {
    proveContract: () => prove(),
    proveWithSpec: async () => {const chosen = await chooseCompanion(false); if (chosen) return prove(chosen)},
    proveWithLox: async () => {const chosen = await chooseCompanion(true); if (chosen) return prove(chosen)},
    openProofExample: example,
    tryBridge: async () => {
      const folder = path.join(await example(), 'bridge')
      return prove({spec: path.join(folder, 'Spec.antt'), proof: path.join(folder, 'Proof.antt'), cpp: {file: path.join(folder, 'under.cpp'), symbol: 'FK::under'}})
    },
    replayProof: async () => {const previous = await saved(); return prove(previous.proof.companion, previous)},
    openProof: async () => {
      const {proof} = await saved()
      const files = Object.keys(proof.inventory).filter(file => file.startsWith(proof.row.function + '/') &&
        /^(?:embedded\/)?(?:src\/[A-Za-z]+\.antt|kernels\.log|lox\.json)$/.test(file.slice(proof.row.function.length + 1)))
        .map(file => file.slice(proof.row.function.length + 1)).sort((a,b) => Number(b.endsWith('/Lib.antt')) - Number(a.endsWith('/Lib.antt')))
      if (!files.length) throw Error('No generated proof for this definition.')
      const file = await window.showQuickPick(files, {title: 'Inspect the proof of ' + proof.row.function})
      if (!file) return
      if ((await saved()).proof !== proof) throw stale()
      await show(proof.row.function + '/' + file, await artifact(proof, file))
    },
    saveReport: async () => {
      const {proof} = await saved()
      const target = await window.showSaveDialog({title: 'Save portable Box AnTT verdicts for Rox', filters: {JSON: ['json']}})
      if (!target) return
      if (target.scheme !== 'file' || !target.fsPath.endsWith('.json')) throw Error('Choose a local JSON file.')
      if ((await saved()).proof !== proof) throw stale()
      await fs.writeFile(target.fsPath, JSON.stringify(proof.report.verdicts, null, 2) + '\n', {flag: 'wx', mode: 0o600})
      return target.fsPath
    }
  }
}
