'use strict'

// The rules that a person has read and approved. They are kept outside the project, so that an edit to the
// program can't also edit the approval. The digest decides. The sources only show what changed.
class Approvals {
  constructor(memento, prefix) { Object.assign(this, {memento, prefix}) }

  key(file, id) { return this.prefix + '.rule:' + JSON.stringify([file, id]) }
  get(file, id) { return this.memento.get(this.key(file, id)) }
  forget(file, id) { return this.memento.update(this.key(file, id), undefined) }

  approve(file, id, rule, snapshot) {
    const sources = Object.fromEntries(Object.entries(snapshot.files).map(([name, data]) => [name, data.toString()]))
    return this.memento.update(this.key(file, id), {digest: rule.digest, sources})
  }
}

// 'none' without a rule, and otherwise 'new', 'approved', 'changed' or 'removed'.
function standing(rule, approved) {
  if (!rule) return approved ? 'removed' : 'none'
  if (!approved) return 'new'
  return approved.digest === rule.digest ? 'approved' : 'changed'
}

// The files that differ from the approved ones, with those added and removed.
function changes(approved, snapshot) {
  const now = name => snapshot.files[name]?.toString() || ''
  const names = new Set([...Object.keys(approved.sources), ...Object.keys(snapshot.files)])
  return [...names].filter(name => (approved.sources[name] || '') !== now(name)).sort()
    .map(name => ({file: name, before: approved.sources[name] || '', after: now(name)}))
}

module.exports = {Approvals, standing, changes}
