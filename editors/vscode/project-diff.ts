// A comparison is read-only. Never import an export into local approvals.
import path from 'node:path'
import type * as VSCode from 'vscode'
import type {ApprovedRules} from './core/types.ts'
import {portable} from './core/approvals.ts'
import {hash} from './core/text.ts'
import type {Statement} from './project-review.ts'

type Contract = Statement['contract']
type Saved = {digest: string, contract?: unknown}

// Match the CLI's stable object ordering even after pretty-printing an export.
function sorted(value: unknown): unknown {
  if (Array.isArray(value)) return value.map(sorted)
  if (value && typeof value === 'object')
    return Object.fromEntries(Object.keys(value).sort().map(k => [k, sorted((value as Record<string, unknown>)[k])]))
  return value
}

// A review must not silently omit a field added by a newer engine.
export function readableContract(c: Contract) {
  const keys = (row: object, allowed: string[]) => !!row && Object.keys(row).every(k => allowed.includes(k))
  const string = (v: unknown) => typeof v === 'string'
  const strings = (v: unknown) => Array.isArray(v) && v.every(string)
  const input = (v: Contract['sites']) => v === null || (keys(v, ['path', 'sha256']) && string(v.path) && string(v.sha256))
  return keys(c, ['name', 'owner', 'kind', 'statement', 'given', 'subjects', 'scope', 'spec', 'sites'])
    && [c.name, c.owner, c.kind, c.statement].every(string) && strings(c.given) && input(c.spec) && input(c.sites)
    && Array.isArray(c.subjects) && c.subjects.length > 0 && c.subjects.every(s =>
      keys(s, ['name', 'engine', 'symbol', 'source', 'target']) && [s.name, s.engine, s.symbol, s.source].every(string)
      && (s.target === null || string(s.target)))
    && Array.isArray(c.scope) && c.scope.every(s =>
      keys(s, ['unit', 'engine', 'target', 'flags', 'search']) && string(s.unit) && string(s.engine)
      && (s.target === null || string(s.target)) && (s.flags === null || strings(s.flags)) && (s.search === null || strings(s.search)))
}

export function contractLines(contract: Contract) {
  const lines = ['Statement', contract.statement, '', 'Assumptions',
    ...(contract.given.length ? contract.given : ['None listed by the engine.']), '', 'Subjects']
  for (const s of contract.subjects) {
    lines.push(s.name + ' · ' + s.engine + ' · ' + s.symbol + ' · ' + s.source)
    if (s.target) lines.push('Declared target ' + s.target)
  }
  for (const call of contract.scope) {
    lines.push(call.unit + ' · ' + call.engine + ' · ' + (call.target ?? 'Target unspecified'))
    for (const flag of call.flags ?? []) lines.push('Build flag ' + flag)
    for (const dir of call.search ?? []) lines.push('Search path ' + dir)
  }
  if (contract.spec) lines.push('Specification ' + contract.spec.path + ' · ' + contract.spec.sha256)
  if (contract.sites) lines.push('Compiler sites in ' + contract.sites.path + ' · ' + contract.sites.sha256)
  return lines
}

function text(c: Contract, digest: string) {
  return [c.name + ' · ' + c.owner + ' · ' + c.kind, '', ...contractLines(c), '', 'Statement digest', digest].join('\n')
}

export function compareStatements(old: Saved | undefined, rule: Statement) {
  if (!old?.contract) throw Error('No saved statement text for this claim. A digest alone cannot show the old clause.')
  if (!rule.digest) throw Error('The current statement is unknown. Check the project again.')
  const before = old.contract as Contract
  if (before.name !== rule.name || hash(JSON.stringify(sorted(before))) !== old.digest)
    throw Error('The saved statement does not match this claim and digest.')
  if (!readableContract(before) || !readableContract(rule.contract)) throw Error('This version cannot display all fields of this statement.')
  return {before: text(before, old.digest), after: text(rule.contract, rule.digest)}
}

export function readExport(manifest: string, json: string) {
  const content: ApprovedRules = JSON.parse(json)
  if (!portable(manifest) || content?.tool !== 'unirox' || content.format !== 'approved-rules-1' || !Array.isArray(content.rules)
      || content.rules.some(row => row?.file !== manifest || Object.hasOwn(row, 'elsewhere')
        || typeof row.function !== 'string' || !row.function.trim() || /\p{Cc}/u.test(row.function)
        || typeof row.digest !== 'string' || !/^[0-9a-f]{64}$/.test(row.digest)
        || (row.contract !== undefined && ((row.contract as Partial<Contract> | null)?.name !== row.function
          || hash(JSON.stringify(sorted(row.contract))) !== row.digest)))
      || new Set(content.rules.map(row => row.function)).size !== content.rules.length)
    throw Error('Choose a valid approval file for this project, beside rox.toml or in a parent folder.')
  return content.rules
}

export function fromExport(root: string, file: string, json: string, rule: Statement) {
  const manifest = path.relative(path.dirname(file), path.join(root, 'rox.toml')).split(path.sep).join('/')
  const old = readExport(manifest, json).find(row => row.function === rule.name)
  if (!old) throw Error('The export has no decision for ' + rule.name + '.')
  return compareStatements(old, rule)
}

export function comparisonViews(v: typeof VSCode, context: VSCode.ExtensionContext) {
  const changed = new v.EventEmitter<VSCode.Uri>()
  const scheme = 'rox-claim-diff'
  let serial = 0
  const docs = new Map<string, string>()
  context.subscriptions.push(changed, v.workspace.registerTextDocumentContentProvider(scheme, {
    onDidChange: changed.event,
    provideTextDocumentContent(uri) {
      return docs.get(uri.toString()) ?? 'This comparison has expired. Review the current statement again.'
    }
  }))
  function clear() {
    const open = Array.from(docs.keys())
    docs.clear()
    for (const key of open) changed.fire(v.Uri.parse(key))
  }
  function page(name: string, content: string) {
    const uri = v.Uri.from({scheme, path: '/' + name + '.txt', query: String(serial)})
    docs.set(uri.toString(), content)
    return uri
  }
  return {clear, async show(name: string, label: string, diff: ReturnType<typeof compareStatements>) {
    clear()
    serial++
    const left = page(label, diff.before)
    const right = page('Current', diff.after)
    await v.commands.executeCommand('vscode.diff', left, right, name + ' · ' + label + ' ↔ Current', {preview: false})
    return docs.has(right.toString())
  }}
}
