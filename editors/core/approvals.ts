import type {Approval, ApprovedRules, Rule, Snapshot, Standing} from './types.ts'

/** The part of VS Code's Memento that approvals need. */
export interface Store {
  get(key: string): Approval | undefined
  update(key: string, value: Approval | undefined): unknown
}

// The rules that a person has read and approved. They are kept outside the project, so that an edit to the
// program can't also edit the approval. The digest decides. The sources only show what changed.
export class Approvals {
  memento: Store
  prefix: string
  constructor(memento: Store, prefix: string) {
    this.memento = memento
    this.prefix = prefix
  }

  key(file: string, id: string) { return this.prefix + '.rule:' + JSON.stringify([file, id]) }
  get(file: string, id: string) { return this.memento.get(this.key(file, id)) }
  forget(file: string, id: string) { return this.memento.update(this.key(file, id), undefined) }

  approve(file: string, id: string, rule: Pick<Rule, 'digest' | 'contract'>, snapshot: Pick<Snapshot, 'files'>) {
    const sources = Object.fromEntries(Object.entries(snapshot.files).map(([name, data]) => [name, data.toString()]))
    return this.memento.update(this.key(file, id), {digest: rule.digest, contract: rule.contract, sources})
  }
}

// 'none' without a rule, and otherwise 'new', 'approved', 'changed' or 'removed'. A tool gives null for a rule that
// it couldn't read, for example because the proof failed. That says nothing about an approval, so it is 'unknown'.
export function standing(rule: Pick<Rule, 'digest'> | null | undefined, approved?: Pick<Approval, 'digest'>): Standing {
  if (rule === null) return approved ? 'unknown' : 'none'
  if (!rule) return approved ? 'removed' : 'none'
  if (!approved) return 'new'
  return approved.digest === rule.digest ? 'approved' : 'changed'
}

// The files that differ from the approved ones, with those added and removed.
export function changes(approved: Pick<Approval, 'sources'>, snapshot: Pick<Snapshot, 'files'>) {
  const now = (name: string) => snapshot.files[name]?.toString() || ''
  const names = new Set([...Object.keys(approved.sources), ...Object.keys(snapshot.files)])
  return [...names].filter(name => (approved.sources[name] || '') !== now(name)).sort()
    .map(name => ({file: name, before: approved.sources[name] || '', after: now(name)}))
}

const FORMAT = 'approved-rules-1'

// Does this path mean the same on every machine? It stays inside its folder and has only `/`.
export const portable = (file: string) => !/^([/\\]|[A-Za-z]:)|\\|(^|\/)\.\.(\/|$)/.test(file)

// The text of a file that a project can commit, so that a build on any machine can hold the code to what was approved.
// It has no full path, name or date. `before` is the file's text so far, and `file` is relative to it, with `/`.
// `approvals` maps each function that was checked to its approval, or to nothing if it has none.
// The editor only writes this file. It never reads an approval from it.
export function exported(tool: string, before: string | undefined, file: string, approvals: Record<string, Pick<Approval, 'digest' | 'contract'> | undefined>) {
  const old: ApprovedRules = before ? JSON.parse(before) : {format: FORMAT, tool, rules: []}
  if (old.format !== FORMAT || old.tool !== tool || !Array.isArray(old.rules)) throw Error('That file has something else in it.')
  if (!portable(file)) throw Error('Keep the approved rules in a folder that holds the source.')
  const rules = old.rules.filter(rule => rule.file !== file || !Object.hasOwn(approvals, rule.function))
  for (const [id, approval] of Object.entries(approvals)) {
    if (approval) rules.push({file, function: id, digest: approval.digest, ...(approval.contract ? {contract: approval.contract} : {})})
  }
  const order = (rule: ApprovedRules['rules'][number]) => rule.file + '\0' + rule.function
  rules.sort((a, b) => order(a) < order(b) ? -1 : 1)
  return JSON.stringify({format: FORMAT, tool, rules}, null, 2) + '\n'
}

