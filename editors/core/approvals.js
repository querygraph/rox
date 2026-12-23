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
    return this.memento.update(this.key(file, id), {digest: rule.digest, contract: rule.contract, sources})
  }
}

// 'none' without a rule, and otherwise 'new', 'approved', 'changed' or 'removed'. A tool gives null for a rule that
// it couldn't read, for example because the proof failed. That says nothing about an approval, so it is 'unknown'.
function standing(rule, approved) {
  if (rule === null) return approved ? 'unknown' : 'none'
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

const FORMAT = 'approved-rules-1'

// The text of a file that a project can commit, so that a build on any machine can hold the code to what was approved.
// It has no full path, name or date. `before` is the file's text so far, and `file` is relative to it, with `/`.
// `approvals` maps each function that was checked to its approval, or to nothing if it has none.
// The editor only writes this file. It never reads an approval from it.
function exported(tool, before, file, approvals) {
  const old = before ? JSON.parse(before) : {format: FORMAT, tool, rules: []}
  if (old.format !== FORMAT || old.tool !== tool || !Array.isArray(old.rules)) throw Error('That file has something else in it.')
  if (/^([/\\]|[A-Za-z]:)|\\|(^|\/)\.\.(\/|$)/.test(file)) throw Error('Keep the approved rules in a folder that holds the source.')
  const rules = old.rules.filter(rule => rule.file !== file || !Object.hasOwn(approvals, rule.function))
  for (const [id, approval] of Object.entries(approvals)) {
    if (approval) rules.push({file, function: id, digest: approval.digest, ...(approval.contract ? {contract: approval.contract} : {})})
  }
  const order = rule => rule.file + '\0' + rule.function
  rules.sort((a, b) => order(a) < order(b) ? -1 : 1)
  return JSON.stringify({format: FORMAT, tool, rules}, null, 2) + '\n'
}

module.exports = {Approvals, standing, changes, exported}
