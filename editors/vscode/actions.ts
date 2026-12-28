import path from 'node:path'
import type * as VSCode from 'vscode'

type Item = {command: string, title: string, category?: string}
type Choice = {label: string, description?: string, command: string}

// Only offer commands contributed by this build. A standalone Rust installation has fewer tools.
export function actions(filename: string, commands: Item[]) {
  const declared = new Map(commands.map(item => [item.command, item]))
  const sections: {name: string, choices: Choice[]}[] = []
  const group = (name: string, keys: string[]) => {
    const choices = keys.flatMap(command => {
      const item = declared.get(command)
      return item ? [{command, label: item.title, description: item.category}] : []
    })
    if (choices.length) sections.push({name, choices})
  }
  const language = new Map([['.rs', 'rox'], ['.ml', 'vox'], ['.blood', 'box']]).get(path.extname(filename))
  if (language) {
    const file = ['verifyFunction', 'selectFunction', 'verifyFile', 'showResults']
    if (language === 'rox') file.push('reviewCurrent')
    if (language === 'vox') file.push('openProof')
    group(path.basename(filename), file.map(key => language + '.' + key))
  } else if (filename.endsWith('.rt')) {
    group(path.basename(filename), ['rox.verifyRattle'])
  }
  group('Packages and the Den', ['rat.showPackages', 'rat.check', 'rox.reviewRelease'])
  group('Saved evidence', ['rox.reviewReport', 'rox.compareReports', 'rox.checkReplay'])
  group('Examples and setup', ['rox.openExample', 'vox.openExample', 'vox.runTypeSecExample', 'rox.checkSetup', 'vox.checkSetup', 'box.checkSetup'])
  return sections
}

export async function pickAction(vscode: typeof VSCode, declared: Item[]) {
  const {window, commands, QuickPickItemKind} = vscode
  const doc = window.activeTextEditor?.document
  const file = doc?.uri.scheme === 'file' ? doc.fileName : ''
  const choices: (VSCode.QuickPickItem & {command?: string})[] = []
  for (const group of actions(file, declared)) {
    choices.push({label: group.name, kind: QuickPickItemKind.Separator}, ...group.choices)
  }
  const item = await window.showQuickPick(choices, {title: 'Rox · Continuous Proving', matchOnDescription: true})
  if (!item?.command || window.activeTextEditor?.document !== doc) return
  return commands.executeCommand(item.command)
}
