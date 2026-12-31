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
  const suffix = path.extname(filename)
  const language = ['.cpp', '.cc', '.cxx', '.C', '.hh', '.hpp', '.hxx', '.h'].includes(suffix)
    ? 'lox' : new Map([['.rs', 'rox'], ['.ml', 'vox'], ['.blood', 'box']]).get(suffix)
  if (language) {
    const file = ['verifyFunction', 'selectFunction', 'verifyFile', 'showResults']
    if (language === 'rox') file.push('reviewCurrent')
    if (language === 'vox') file.push('openProof')
    if (language === 'lox') file.push('openProof', 'reviewRule', 'reviewCurrent', 'replayProof', 'saveReport')
    if (language === 'box') file.push('proveContract', 'proveWithSpec', 'proveWithLox', 'replayProof', 'openProof', 'saveReport')
    group(path.basename(filename), file.map(key => language + '.' + key))
  } else if (filename.endsWith('.rt')) {
    group(path.basename(filename), ['rox.verifyRattle'])
  }
  group('Lessons', [...(language === 'lox' && !declared.has('lox.verifyFunction') ? ['rox.lesson.cpp.open'] : []),
    'rox.openLessons', 'rox.checkLessonSetup', 'rox.lessonInstallation', 'rox.showLessonExamples'])
  group('Project claims · rox.toml', ['rox.checkProject', 'rox.proveProject', 'rox.replayProject', 'rox.selectClaims',
    ...(filename && path.basename(filename) !== 'rox.toml' ? ['rox.selectFileClaims', 'rox.compareProjectFile'] : []),
    'rox.reviewProjectClaim', 'rox.showProjectEvidence', 'rox.exportProjectReviews'])
  group('Packages and the Den', ['rat.showPackages', 'rat.check', 'rox.reviewRelease'])
  group('Saved evidence', ['rox.reviewReport', 'rox.compareReports', 'rox.checkReplay'])
  group('Examples and setup', ['rox.openExample', 'vox.openExample', 'vox.runTypeSecExample', 'lox.openExample', 'lox.runTypeSecExample',
    'box.openProofExample', 'box.tryBridge', 'rox.checkSetup', 'vox.checkSetup', 'box.checkSetup', 'lox.checkSetup'])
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
