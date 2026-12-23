import * as vscode from 'vscode'
import {functions} from './text.ts'
import type {Item} from './text.ts'
import type {Adapter, Found, FunctionList, Options, Result, Standing} from './types.ts'
import {headline} from './verdicts.ts'

interface Read<L> {data: L, items: Item[]}
interface Kept<L> {parsed: Promise<Read<L>>, version: number, abort: AbortController, document: vscode.TextDocument}

/** What the links need to know of the check that is shown. */
export interface Shown {file: string, id?: string, running: boolean, result?: Pick<Result, 'functions'>}

// The links above functions. A file is read again after a pause in typing. Only a command starts a proof.
export class Outline<L extends FunctionList, R, F extends Found> implements vscode.CodeLensProvider {
  adapter: Adapter<L, R, F>
  options: () => Options
  state: () => Shown | undefined
  standing: (id: string) => Standing
  cache = new Map<string, Kept<L>>()
  changed = new vscode.EventEmitter<void>()
  onDidChangeCodeLenses: vscode.Event<void>

  constructor(adapter: Adapter<L, R, F>, options: () => Options, state: () => Shown | undefined, standing: (id: string) => Standing) {
    this.adapter = adapter
    this.options = options
    this.state = state
    this.standing = standing
    this.onDidChangeCodeLenses = this.changed.event
  }

  get(document: vscode.TextDocument): Promise<Read<L>> {
    const file = document.fileName, version = document.version
    const old = this.cache.get(file)
    if (old?.document === document && old.version === version) return old.parsed
    this.forget(file)
    const abort = new AbortController(), text = document.getText()
    const parsed = Promise.resolve(this.adapter.outline({file, text, options: this.options(), signal: abort.signal}))
      .then(data => {
        abort.signal.throwIfAborted()
        return {data, items: functions(text, data)}
      })
    this.cache.set(file, {parsed, version, abort, document})
    parsed.catch(() => { if (this.cache.get(file)?.parsed === parsed) this.cache.delete(file) })
    return parsed
  }

  forget(file: string) {
    this.cache.get(file)?.abort.abort()
    this.cache.delete(file)
  }
  refresh() { this.changed.fire() }
  clear() {
    for (const file of this.cache.keys()) this.forget(file)
    this.refresh()
  }
  dispose() {
    for (const file of this.cache.keys()) this.forget(file)
    this.changed.dispose()
  }

  async provideCodeLenses(document: vscode.TextDocument, token: vscode.CancellationToken) {
    if (!vscode.workspace.isTrusted || !this.options().codeLens) return []
    const version = document.version
    if (document.isDirty) await new Promise(resolve => setTimeout(resolve, 400))
    if (token.isCancellationRequested || version !== document.version || document.isClosed) return []
    let items: Item[]
    try {
      ({items} = await this.get(document))
    } catch {
      return [] // A command shows what went wrong. Typing shouldn't.
    }
    if (token.isCancellationRequested || version !== document.version) return []
    const {name} = this.adapter
    return items.map(item => {
      const range = new vscode.Range(document.positionAt(item.nameStart), document.positionAt(item.nameEnd))
      return new vscode.CodeLens(range, {title: this.title(document.fileName, item) || '$(verified) ' + name + ': Verify ' + item.shown,
        command: this.adapter.id + '.verifyFunction', arguments: [document.uri, version, item.id],
        tooltip: 'Verify ' + item.shown + ' and what it calls, in this version of the file.'})
    })
  }

  title(file: string, item: Item) {
    const state = this.state()
    if (!state) return
    if (state.running) return state.file === file && state.id === item.id ? '$(sync~spin) ' + this.adapter.name + ': Checking ' + item.shown : undefined
    const found = state.file === file && state.result?.functions[item.id]
    if (!found) return
    const {icon, sentence} = headline(found, this.standing(item.id))
    return '$(' + icon + ') ' + this.adapter.name + ': ' + sentence
  }
}

