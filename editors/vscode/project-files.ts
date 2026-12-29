// File comparisons describe the text at review time. They never determine
// proof status or the identity of the statement used by the CI gate.
import type * as VSCode from 'vscode'
import {hash} from './core/text.ts'
import type {Approval} from './core/types.ts'
import type {Current, Statement} from './project-review.ts'

export function claimFiles(rule: Statement) {
  const paths = [...rule.contract.subjects.map(s => s.source), rule.contract.spec?.path, rule.proof]
  return [...new Set(paths.filter((name): name is string => !!name))]
}

// Keep only the selected claim's own files. No proof artifacts, unrelated
// sources, machine paths or file contents go into the exported decisions.
export function reviewFiles(project: Current, rule: Statement) {
  const entries: [string, Buffer][] = []
  for (const name of claimFiles(rule)) {
    const bytes = project.files?.get(name)
    if (!bytes) continue
    if (hash(bytes.toString()) !== project.report.sources[name])
      throw Error('Cannot save the checked text of ' + name + ' for review. Check the project again.')
    entries.push([name, bytes])
  }
  return Object.fromEntries(entries)
}

export function previousText(old: (Approval & {elsewhere?: boolean}) | undefined, file: string) {
  if (!old || old.elsewhere || !Object.hasOwn(old.sources, file)) return
  const text = old.sources[file]
  if (typeof text !== 'string') throw Error('Unreadable text at approval for ' + file)
  return text
}

export function changedFiles(project: Current, rule: Statement, old?: Approval) {
  return claimFiles(rule).filter(file => {
    const text = previousText(old, file)
    return text !== undefined && Object.hasOwn(project.report.sources, file) && hash(text) !== project.report.sources[file]
  })
}

// The left side is frozen. The right side is the real document, including
// unsaved edits. Opening a comparison neither runs a proof nor saves a file.
export function fileDiffs(context: VSCode.ExtensionContext) {
  let page: ReturnType<typeof import('./core/documents.ts').documents> | undefined
  return async (v: typeof VSCode, name: string, file: string, before: string, right: VSCode.Uri) => {
    const {documents} = await import('./core/documents.ts')
    page ??= documents(context, 'rox-at-approval')
    const left = page('At approval/' + file, before)
    await v.commands.executeCommand('vscode.diff', left, right, name + ' · ' + file + ' · At approval ↔ Working file', {preview: false})
    return true
  }
}
