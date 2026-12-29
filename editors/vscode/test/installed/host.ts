// A second extension is the test driver. Rox itself is an installed production extension.
import assert from 'node:assert/strict'
import {execFile, spawnSync} from 'node:child_process'
import fs from 'node:fs/promises'
import os from 'node:os'
import path from 'node:path'
import * as vscode from 'vscode'

const execute = (command: string, ...args: unknown[]): Thenable<any> => vscode.commands.executeCommand(command, ...args)
async function until<T>(get: () => Promise<T>, why: string): Promise<NonNullable<T>> {
  for (let i = 0; i < 120; i++) {
    const value = await get()
    if (value) return value
    await new Promise(done => setTimeout(done, 125))
  }
  throw Error(why)
}

// Run against an installed candidate or the local extension under development.
// The client-only test uses an explicitly selected Rat double outside the extension.
async function projectClaims(folder: string, extension: string) {
  const commands = new Set(await vscode.commands.getCommands(true))
  for (const action of ['checkProject', 'proveProject', 'replayProject', 'selectClaims', 'selectFileClaims', 'showProjectEvidence',
    'compareProjectFile', 'compareProjectInput',
    'reviewProjectClaim', 'compareProjectClaim', 'compareProjectExport', 'approveProjectClaim', 'forgetProjectReview', 'exportProjectReviews'])
    assert(commands.has('rox.' + action), action)
  const external = process.env.ROX_TEST_RAT || process.env.ROX_LIVE_RAT
  assert(!(process.env.ROX_TEST_RAT && process.env.ROX_LIVE_RAT))
  if (external) {
    assert(path.isAbsolute(external))
    await vscode.workspace.getConfiguration('rox').update('ratExecutable', external, vscode.ConfigurationTarget.Global)
  }
  const bin = path.join('tool', 'bin', 'rox')
  const cli = await fs.realpath(path.join(extension, 'rox', bin)).catch(() => fs.realpath(path.join(extension, bin)))
  const rat = external || path.join(extension, 'rat/tool/bin/rat')
  // Replay the editor's snapshot, including the unsaved bytes, with its
  // own CLI and Rat. Also compare reviews when the case exports them.
  const exported = vscode.Uri.file(path.join(path.dirname(folder), 'project-review.json'))
  async function compareReplay(editor: {verdicts: unknown, coverage: unknown, statements: unknown, exit: number},
    doc: vscode.TextDocument, review?: 'partial' | 'changed') {
    const overlay = await fs.mkdtemp(path.join(os.tmpdir(), 'rox-cli-review-'))
    try {
      const args = ['replay', '.', '--json']
      if (review) args.push(review === 'changed' ? '--require-reviewed' : '--approved', exported.fsPath)
      if (doc.isDirty) {
        const relative = path.relative(folder, doc.fileName)
        assert(!path.isAbsolute(relative) && !relative.split(path.sep).includes('..'))
        const file = path.join(overlay, relative)
        await fs.mkdir(path.dirname(file), {recursive: true})
        await fs.writeFile(file, doc.getText())
        args.push('--overlay', overlay)
      }
      const result = await new Promise<{code: number | string, stdout: string, stderr: string}>(resolve =>
        execFile(cli, args, {cwd: folder, env: {...process.env, ROX_RAT: rat}, timeout: 600_000, maxBuffer: 1 << 25, encoding: 'utf8'},
          (error, stdout, stderr) => resolve({code: error ? error.code ?? -1 : 0, stdout, stderr})))
      assert.equal(result.code, review === 'changed' ? 1 : editor.exit, result.stderr || result.stdout.slice(0, 1000))
      const report = JSON.parse(result.stdout)
      assert.deepEqual(report.verdicts, editor.verdicts)
      assert.deepEqual(report.coverage, editor.coverage)
      assert.deepEqual(report.statements, editor.statements)
      if (!review) return
      if (review === 'changed') {
        assert.equal(report.run.exit, 0)
        assert.equal(report.review.passed, false)
        assert.deepEqual(report.review.claims, [{name: 'after_post', standing: 'changed'}])
        return
      }
      assert.equal(report.review.passed, true)
      assert.equal(report.review.complete, false)
      assert.equal(report.review.approved, 1)
      assert.deepEqual(report.review.claims[3], {name: 'pair_is_under', standing: 'approved'})
    } finally {
      await fs.rm(overlay, {recursive: true, force: true})
    }
  }
  const run = async (op: string, exit: number) => {
    // A saved file arriving late can invalidate a running check. Keep the
    // last few events on failure without logging project source text.
    const events: string[] = []
    const changes = vscode.workspace.createFileSystemWatcher(new vscode.RelativePattern(folder, '**/*'))
    const record = (kind: string) => (uri: vscode.Uri) => {
      if (events.length === 12) events.shift()
      events.push(kind + ' ' + path.relative(folder, uri.fsPath))
    }
    changes.onDidCreate(record('created'))
    changes.onDidChange(record('changed'))
    changes.onDidDelete(record('deleted'))
    let report
    try { report = await execute('rox.' + op + 'Project') }
    finally { changes.dispose() }
    if (!report) {
      const docs = vscode.workspace.textDocuments
      const unsaved = docs.filter(d => d.isDirty && d.uri.scheme === 'file').map(d => path.relative(folder, d.fileName))
      const output = docs.find(d => d.uri.scheme === 'output' && d.fileName.endsWith('Rox Project Claims'))
      const reason = output?.getText().split('\n').find(line => line.startsWith('Rox · ' + op + ' · '))
      assert.fail(`${op} returned no project report. Unsaved files ${JSON.stringify(unsaved)}. Events ${JSON.stringify(events)}. ${reason ?? 'No diagnostic in the project channel.'}`)
    }
    assert.equal(report?.format, 'rox-claims-1', op + ' did not return a project report')
    assert.equal(!!report.evidence.synthetic_test, !!process.env.ROX_TEST_RAT)
    assert.equal(report.evidence.example, undefined)
    assert.equal(report.exit, exit)
    return report
  }
  async function inspectFileDiff(doc: vscode.TextDocument, original: string, revised: string) {
    const tab = await until(async () => {
      const item = vscode.window.tabGroups.activeTabGroup.activeTab
      const input = item?.input
      if (item && input instanceof vscode.TabInputTextDiff && input.original.scheme === 'rox-at-approval') return {item, input}
    }, 'no source diff for ' + path.basename(doc.fileName))
    const left = await vscode.workspace.openTextDocument(tab.input.original)
    assert.equal(left.getText(), original)
    assert.equal(tab.input.modified.toString(), doc.uri.toString())
    assert.equal((await vscode.workspace.openTextDocument(tab.input.modified)).getText(), revised)
    assert(doc.isDirty)
    assert.equal(await fs.readFile(doc.fileName, 'utf8'), original)
    assert(await vscode.window.tabGroups.close(tab.item))
    await vscode.window.showTextDocument(doc, {preview: false})
  }
  async function compareEdit(file: string, before: string, after: string, checkEdit?: () => Promise<void>) {
    const doc = await vscode.workspace.openTextDocument(path.join(folder, file))
    await vscode.window.showTextDocument(doc, {preview: false})
    const text = doc.getText()
    const at = text.indexOf(before)
    assert(at >= 0, file)
    const edit = new vscode.WorkspaceEdit()
    edit.replace(doc.uri, new vscode.Range(doc.positionAt(at), doc.positionAt(at + before.length)), after)
    assert(await vscode.workspace.applyEdit(edit))
    assert.equal(await execute('rox.compareProjectFile'), true, 'no comparison before a proof run')
    await inspectFileDiff(doc, text, text.replace(before, after))
    if (checkEdit) {
      await checkEdit()
      await vscode.window.showTextDocument(doc, {preview: false})
    }
    await execute('workbench.action.files.revert')
    await until(async () => !doc.isDirty && doc.getText() === text, 'work in progress did not revert')
  }
  async function compareClause(view: vscode.TextDocument, name: string, digest: string, clause: string) {
    const lenses: vscode.CodeLens[] = await execute('vscode.executeCodeLensProvider', view.uri, 32)
    const saved = await fs.readFile(exported.fsPath, 'utf8')
    const pages: vscode.TextDocument[] = []
    for (const [command, label] of [['compareProjectClaim', 'Approved'], ['compareProjectExport', 'Export']]) {
      const link = lenses.find(l => l.command?.command === 'rox.' + command)?.command
      assert(link, command)
      assert.deepEqual(link.arguments, [name, digest])
      assert.equal(await execute(link.command, ...link.arguments, ...(label === 'Export' ? [exported] : [])), true)
      const input = await until(async () => {
        const tab = vscode.window.tabGroups.activeTabGroup.activeTab?.input
        if (tab instanceof vscode.TabInputTextDiff && tab.original.path === '/' + label + '.txt') return tab
      }, 'no diff against ' + label)
      assert.equal(input.original.scheme, 'rox-claim-diff')
      assert.equal(input.modified.scheme, 'rox-claim-diff')
      const left = await vscode.workspace.openTextDocument(input.original)
      const right = await vscode.workspace.openTextDocument(input.modified)
      assert(left.getText().includes('r > n') && !left.getText().includes(clause))
      assert(right.getText().includes(clause))
      // Strengthening the precondition leaves the postcondition unchanged.
      assert.equal(right.getText().includes('r > n'), clause === 'n < 100')
      for (const page of [left, right]) {
        assert.match(page.getText(), /Assumptions[\s\S]*Subjects[\s\S]*words\/words.blood/)
        assert.doesNotMatch(page.getText(), /"statement":/)
        pages.push(page)
      }
      // The diff is read-only. A command from a pane cannot approve it.
      assert.equal(await execute('rox.approveProjectClaim', digest), undefined)
      await vscode.window.showTextDocument(view, {preview: false})
      assert.match(view.getText(), /Statement review · changed/)
    }
    assert.equal(await fs.readFile(exported.fsPath, 'utf8'), saved)
    return pages
  }
  const files = await fs.readdir(folder)
  const conditional = files.includes('words') && !files.includes('bridge')
  if (files.includes('postage') || files.includes('src') || conditional) {
    const rust = files.includes('src')
    const [file, name, before, after] = conditional
      ? ['words/words.blood', 'after_post', 'r > n', 'r != 10']
      : rust
        ? ['src/lib.rs', 'half_safe', 'n / 2', 'n / n']
        : ['postage/rate.ml', 'quote_standard', '< 5000', '< 5001']
    const doc = await vscode.workspace.openTextDocument(path.join(folder, file))
    await vscode.window.showTextDocument(doc, {preview: false})
    const text = doc.getText()
    const at = text.indexOf(before)
    assert(at >= 0)
    const marks = () => vscode.languages.getDiagnostics(doc.uri).filter(d => d.source === 'Rox' && d.code === name)
    const reopen = process.env.ROX_TEST_PASS === 'reopen'
    const good = await run(reopen ? 'replay' : 'check', 0)
    assert.deepEqual(good.run.selection, [name])
    assert.equal(good.coverage.proved, 1)
    assert.equal(marks().length, 0)
    if (conditional) {
      await execute('rox.reviewProjectClaim', name)
      const view = vscode.window.activeTextEditor!.document
      assert.equal(view.uri.scheme, 'rox-claim')
      assert.match(view.getText(), /if the function returns normally/)
      if (reopen) {
        assert.match(view.getText(), /Statement review · approved/)
        assert.equal(await execute('rox.forgetProjectReview', name), true)
      } else {
        assert.match(view.getText(), /Statement review · new/)
        const digest = good.statements[0].digest
        assert(digest)
        assert.equal(await execute('rox.approveProjectClaim', digest), digest)
        await until(async () => view.getText().includes('Statement review · approved'), 'approval missing')
        assert.equal(await execute('rox.exportProjectReviews', exported), 1)
        await compareEdit(file, 'ensures {', 'requires n < 100\n    ensures {', async () => {
          const restricted = await run('check', 0)
          assert.equal(restricted.coverage.proved, 1)
          const rule = restricted.statements[0]
          assert.equal(rule.contract.statement, good.statements[0].contract.statement)
          assert.match(rule.contract.given.join('\n'), /n < 100/)
          assert.notEqual(rule.digest, digest)
          await execute('rox.reviewProjectClaim', name)
          const changed = vscode.window.activeTextEditor!.document
          assert.match(changed.getText(), /Statement review · changed/)
          await compareClause(changed, name, rule.digest, 'n < 100')
          await compareReplay(restricted, doc, 'changed')
        })
        await vscode.window.showTextDocument(doc, {preview: false})
      }
    }
    if (!reopen) {
      let previous = before
      let pages: vscode.TextDocument[] = []
      if (conditional) {
        const weaker = new vscode.WorkspaceEdit()
        previous = 'r >= n'
        weaker.replace(doc.uri, new vscode.Range(doc.positionAt(at), doc.positionAt(at + before.length)), previous)
        assert(await vscode.workspace.applyEdit(weaker))
        const proven = await run('check', 0)
        assert.equal(proven.coverage.proved, 1)
        await execute('rox.reviewProjectClaim', name)
        const view = vscode.window.activeTextEditor!.document
        assert.match(view.getText(), /Proof · proved[\s\S]*Statement review · changed/)
        assert.match(view.getText(), /Files changed since approval\nwords\/words.blood/)
        pages = await compareClause(view, name, proven.statements[0].digest, previous)
        await compareReplay(proven, doc, 'changed')
        assert.equal(await execute('rox.compareProjectInput'), true)
        await inspectFileDiff(doc, text, text.replace(before, previous))
        await vscode.window.showTextDocument(doc, {preview: false})
      }
      const change = new vscode.WorkspaceEdit()
      change.replace(doc.uri, new vscode.Range(doc.positionAt(at), doc.positionAt(at + previous.length)), after)
      assert(await vscode.workspace.applyEdit(change))
      assert(doc.isDirty)
      await until(async () => pages.every(page => page.isClosed || page.getText().includes('expired')), 'stale diff after edit')
      assert.equal(await execute('rox.replayProject'), undefined, 'stale replay supplied an answer')
      const failing = await run('check', 1)
      assert.equal(await fs.readFile(doc.fileName, 'utf8'), text)
      assert.deepEqual(failing.run.selection, [name])
      const claim = failing.evidence.claims[0]
      const mark = await until(async () => marks()[0], 'no diagnostic for ' + name)
      assert.equal(mark.range.start.line, claim.source.line - 1)
      assert.equal(mark.severity, rust ? vscode.DiagnosticSeverity.Warning : vscode.DiagnosticSeverity.Error)
      assert.equal(claim.verdict, rust ? 'open' : 'refuted')
      await execute('rox.reviewProjectClaim', name)
      const view = vscode.window.activeTextEditor!.document
      assert.equal(view.uri.scheme, 'rox-claim')
      if (rust) {
        assert.match(view.getText(), /safe · proved\nnever panics · open/)
        assert.match(mark.message, /n == 0/)
      } else if (conditional) {
        await until(async () => view.getText().includes('Statement review · changed'), 'old clause approval reused')
        assert.match(view.getText(), /Normal return and failed clause checked by antt-/)
        assert.match(mark.message, /at \(n = 9\)\. Box computed result = 10\./)
        assert.deepEqual(claim.witness.returned, {result: '10'})
        assert.notEqual(failing.statements[0].digest, good.statements[0].digest)
        await compareClause(view, name, failing.statements[0].digest, after)
      } else {
        assert.match(view.getText(), /Checked by vox/)
        assert.match(mark.message, /Refuted in the Vox model.*5000.*499/)
        assert.deepEqual(claim.checkers, [])
      }
      await compareReplay(failing, doc)
      await vscode.window.showTextDocument(doc, {preview: false})
      assert.deepEqual((await run('replay', 1)).verdicts, failing.verdicts)
      await execute('workbench.action.files.revert')
      await until(async () => !doc.isDirty && !marks().length, 'stale diagnostic after repair')
      assert.equal(doc.getText(), text)
      assert.deepEqual((await run('prove', 0)).verdicts, good.verdicts)
    }
    return fs.writeFile(process.env.ROX_TEST_RECEIPT!, name + ' passed')
  }
  const cpp = await vscode.workspace.openTextDocument(path.join(folder, 'bridge/under.cpp'))
  const blood = vscode.Uri.file(path.join(folder, 'words/words.blood'))
  const text = cpp.getText()
  const at = text.indexOf('<< 32')
  assert(at >= 0)
  await vscode.window.showTextDocument(cpp, {preview: false})
  const marks = () => vscode.languages.getDiagnostics(blood).filter(d => d.source === 'Rox' && d.code === 'pair_is_under')
  const expect = async (op: string, exit: number) => {
    const report = await run(op, exit)
    assert.deepEqual(report.run.selection, ['pair_checks', 'pair_safe', 'pair_post', 'pair_is_under'])
    assert.deepEqual(report.evidence.claims.map((c: {verdict: string}) => c.verdict),
      ['proved', 'proved', 'proved', exit === 0 ? 'proved' : 'refuted'])
    return report
  }
  const review = async (standing: string) => {
    await execute('rox.reviewProjectClaim', 'pair_is_under')
    const doc = vscode.window.activeTextEditor!.document
    assert.equal(doc.uri.scheme, 'rox-claim')
    await until(async () => doc.getText().includes('Statement review · ' + standing), 'expected review ' + standing)
    for (const word of ['pair_is_under', 'words.pair', 'FK::under', 'bridge/Spec.antt', 'bridge/Proof.antt'])
      assert(doc.getText().includes(word), word)
    return doc
  }
  const useLink = async (doc: vscode.TextDocument, command: string, file?: string) => {
    const link = await until(async () => {
      const lenses: vscode.CodeLens[] = await execute('vscode.executeCodeLensProvider', doc.uri, 32)
      return lenses.find(l => l.command?.command === 'rox.' + command && (!file || l.command?.arguments?.[0] === file))?.command
    }, 'No project link for ' + command)
    return execute(link.command, ...(link.arguments ?? []))
  }
  if (process.env.ROX_TEST_PASS === 'reopen') {
    // No check in this session yet. A half-written proof should still
    // be comparable to the file at the time of the original decision.
    await compareEdit('bridge/Proof.antt', 'proof_pair row sub =', 'proof_pair row sub = ?')
    // Rename a bound variable in a valid proof. Prove it again, keeping
    // the original statement approval and showing the authored edit.
    const file = 'bridge/Proof.antt'
    const proof = await vscode.workspace.openTextDocument(path.join(folder, file))
    await vscode.window.showTextDocument(proof, {preview: false})
    const original = proof.getText()
    const old = 'λ i. (low32 sub i, high32 row i)'
    const revised = original.replace(old, 'λ j. (low32 sub j, high32 row j)')
    assert.notEqual(original, revised)
    const edit = new vscode.WorkspaceEdit()
    edit.replace(proof.uri, new vscode.Range(proof.positionAt(0), proof.positionAt(original.length)), revised)
    assert(await vscode.workspace.applyEdit(edit))
    assert.deepEqual(await execute('rox.selectFileClaims'), ['pair_is_under'])
    const answer = await run('prove', 0)
    assert.equal(answer.coverage.proved, 1)
    const changed = await review('approved')
    assert.match(changed.getText(), /Files changed since approval\nbridge\/Proof.antt\nThe statement still matches/)
    assert.equal(await useLink(changed, 'compareProjectInput', file), true)
    await inspectFileDiff(proof, original, revised)
    await execute('workbench.action.files.revert')
    await until(async () => !proof.isDirty && proof.getText() === original, 'could not restore original proof')
    await vscode.window.showTextDocument(cpp, {preview: false})
    await execute('rox.selectClaims', ['pair_checks', 'pair_safe', 'pair_post', 'pair_is_under'])
    await expect('replay', 0)
    assert.equal(marks().length, 0)
    const saved = await review('approved')
    assert.equal(await useLink(saved, 'forgetProjectReview'), true)
    await until(async () => saved.getText().includes('Statement review · new'), 'forgotten approval persisted')
  } else {
    const selection = ['pair_safe', 'pair_post']
    assert.deepEqual(await execute('rox.selectClaims', [...selection].reverse()), selection)
    const partial = await run('check', 0)
    assert.deepEqual(partial.run.selection, selection)
    assert.equal(partial.coverage.requested, 2)
    assert.equal(partial.coverage.declared, 4)
    assert.deepEqual(partial.coverage.units.names, ['pair'])
    const subset = await run('replay', 0)
    assert.deepEqual(subset.verdicts, partial.verdicts)
    await vscode.window.showTextDocument(cpp, {preview: false})
    assert.deepEqual(await execute('rox.selectFileClaims'), ['pair_is_under'])
    const equality = await run('check', 0)
    assert.deepEqual(equality.run.selection, ['pair_is_under'])
    assert.deepEqual(equality.coverage.units.names, ['pair', 'under'])
    assert.equal(equality.coverage.requested, 1)
    await execute('rox.selectClaims', ['pair_checks', ...selection, 'pair_is_under'])
    const original = await expect('check', 0)
    const statement = await review('new')
    const digest = await useLink(statement, 'approveProjectClaim')
    assert.equal(digest, original.statements[3].digest)
    await until(async () => statement.getText().includes('Statement review · approved'), 'approval was not displayed')
    assert.equal(await execute('rox.exportProjectReviews', exported), 1)
    const decisions = JSON.parse(await fs.readFile(exported.fsPath, 'utf8'))
    assert.equal(decisions.tool, 'unirox')
    assert.equal(decisions.rules[0].function, 'pair_is_under')
    assert.equal(decisions.rules[0].digest, digest)
    assert(!Object.hasOwn(decisions.rules[0], 'sources'))
    assert(!JSON.stringify(decisions).includes('proof_pair row sub'))
    await compareReplay(original, cpp, 'partial')
    await useLink(statement, 'openProjectInput', 'bridge/Proof.antt')
    assert.equal(vscode.window.activeTextEditor?.document.fileName, path.join(folder, 'bridge/Proof.antt'))
    await vscode.window.showTextDocument(cpp, {preview: false})
    const change = new vscode.WorkspaceEdit()
    change.replace(cpp.uri, new vscode.Range(cpp.positionAt(at), cpp.positionAt(at + 5)), '<< 31')
    assert(await vscode.workspace.applyEdit(change))
    assert(cpp.isDirty)
    await until(async () => statement.isClosed || statement.getText().includes('expired'), 'stale statement remained visible')
    assert.equal(await execute('rox.replayProject'), undefined, 'stale replay supplied an answer')
    const broken = await expect('check', 1)
    assert.equal(await fs.readFile(cpp.fileName, 'utf8'), text)
    const error = await until(async () => marks()[0], 'missing diagnostic for the refuted equality')
    assert.equal(error.range.start.line, broken.evidence.claims[3].source.line - 1)
    assert.equal(error.severity, vscode.DiagnosticSeverity.Error)
    assert.match(error.message, /4294967296.*2147483648/)
    const failing = await review('approved')
    assert.match(failing.getText(), /Proof · refuted/)
    assert.match(failing.getText(), /Files changed since approval\nbridge\/under.cpp/)
    assert.equal(await useLink(failing, 'compareProjectInput', 'bridge/under.cpp'), true)
    await inspectFileDiff(cpp, text, text.replace('<< 32', '<< 31'))
    await vscode.window.showTextDocument(failing, {preview: false})
    await useLink(failing, 'openProjectInput', 'bridge/under.cpp')
    assert.equal(vscode.window.activeTextEditor?.document.fileName, cpp.fileName)
    const replay = await expect('replay', 1)
    assert.deepEqual(replay.verdicts, broken.verdicts)
    await compareReplay(replay, cpp, 'partial')
    await execute('rox.showProjectEvidence')
    assert.deepEqual(JSON.parse(vscode.window.activeTextEditor!.document.getText()), replay)
    await vscode.window.showTextDocument(cpp, {preview: false})
    assert.deepEqual(await execute('rox.selectFileClaims'), ['pair_is_under'])
    assert.equal(await execute('rox.replayProject'), undefined, 'file selection reused stale evidence')
    const edited = await run('check', 1)
    assert.deepEqual(edited.run.selection, ['pair_is_under'])
    assert.equal(edited.coverage.refuted, 1)
    assert.equal(edited.coverage.proved, 0)
    assert.deepEqual((await run('replay', 1)).verdicts, edited.verdicts)
    await vscode.window.showTextDocument(cpp, {preview: false})
    await execute('workbench.action.files.revert')
    await until(async () => !cpp.isDirty && marks().length === 0, 'the old diagnostic survived a repair')
    assert.equal(cpp.getText(), text)
    if (process.env.ROX_TEST_RAT) {
      // The double returns a positive answer bound to these edited bytes.
      // The same name alone cannot put this source in the reviewed set.
      const different = new vscode.WorkspaceEdit()
      different.insert(cpp.uri, cpp.positionAt(text.length), '// outside the reviewed example\n')
      assert(await vscode.workspace.applyEdit(different))
      assert.equal(await execute('rox.checkProject'), undefined, 'unsupported C++ input received a proof')
      await execute('workbench.action.files.revert')
      await until(async () => !cpp.isDirty && cpp.getText() === text, 'could not restore the reviewed source')
    }
    assert.deepEqual(await execute('rox.selectClaims', original.run.selection), original.run.selection)
    assert.deepEqual((await expect('prove', 0)).verdicts, original.verdicts)
    assert.deepEqual((await expect('replay', 0)).verdicts, original.verdicts)
  }
  await fs.writeFile(process.env.ROX_TEST_RECEIPT!, 'Project commands passed')
}

export async function run() {
  const folder = vscode.workspace.workspaceFolders![0].uri.fsPath
  const ext = vscode.extensions.getExtension('querygraph.rox')
  assert(ext && vscode.workspace.isTrusted)
  const sibling = !!vscode.extensions.getExtension('querygraph.vox')
  const activated = await ext.activate()
  if (process.env.ROX_TEST_PROJECT) {
    if (activated?.failed) assert.deepEqual(activated.failed, [])
    return projectClaims(folder, ext.extensionPath)
  }
  const {failed} = activated
  assert.deepEqual(failed, sibling ? ['vox'] : [])
  const commands = new Set(await vscode.commands.getCommands(true))
  for (const key of ['rox.verifyFunction', 'rox.continuousProving', 'box.verifyFunction', 'rat.check', 'rox.verifyRattle',
    'lox.verifyFunction', 'lox.verifyFile', 'lox.openProof', 'lox.replayProof', 'box.proveContract', 'box.tryBridge', 'box.replayProof'])
    assert(commands.has(key), key)
  const open = async (name: string, text: string) => {
    const file = path.join(folder, name)
    await fs.writeFile(file, text)
    const doc = await vscode.workspace.openTextDocument(file)
    await vscode.window.showTextDocument(doc, {preview: false})
    return doc
  }
  const verify = async (doc: vscode.TextDocument, tool: string, id: string) => {
    const link = await until(async () => {
      const links: vscode.CodeLens[] = await execute('vscode.executeCodeLensProvider', doc.uri, 32)
      const checks = links.filter(l => l.command?.command.endsWith('.verifyFunction'))
      assert(checks.every(l => l.command?.command === tool + '.verifyFunction'))
      return checks.find(l => l.command?.arguments?.[2] === id)?.command
    }, 'No Verify link for ' + id)
    return execute(link.command, ...link.arguments!)
  }
  if (process.env.ROX_TEST_PASS === 'reopen') {
    const doc = await vscode.workspace.openTextDocument(path.join(folder, 'pages.blood'))
    await vscode.window.showTextDocument(doc, {preview: false})
    const result = await verify(doc, 'box', 'pages.count')
    assert.deepEqual([result?.verdict, result?.rule], ['partial', 'approved'], JSON.stringify(result))
    await fs.writeFile(path.join(folder, 'success'), 'Reopened')
    return
  }
  const rs = await open('half.rs', 'pub fn half(n: u32) -> u32 { n / 2 }\n')
  const lenses: vscode.CodeLens[] = await execute('vscode.executeCodeLensProvider', rs.uri, 20)
  assert(lenses.some(l => l.command?.command === 'rox.verifyFunction'))
  // Run with a second extension carrying Vox's old ID to confirm that only Vox yields.
  if (!sibling) {
    assert(commands.has('vox.openProof'))
    assert(commands.has('vox.openTypeSecPolicy'))
  }
  const blood = process.env.BOX_LIVE_BLOOD
  if (blood && !sibling) {
    assert(path.isAbsolute(blood))
    await vscode.workspace.getConfiguration('box').update('blood', blood, vscode.ConfigurationTarget.Global)
    const ready = await execute('box.checkSetup')
    assert.equal(ready.ready, true, ready.message)
    assert.match(ready.rows[1].label, /blood 0\.0\.25 /)
    await open('package.blood', 'Package {\n    name: "pages"\n    version: "0.1.0"\n    caps: []\n}\n')
    const text = 'namespace pages\n\npub fn count(rows: u64, size: u64) -> u64\n    requires size > 0\n    ensures { n => n >= rows / size }\n{\n    let whole = rows / size\n    if rows % size == 0 { whole } else { whole + 1 }\n}\n'
    const doc = await open('pages.blood', text)
    const result = await verify(doc, 'box', 'pages.count')
    assert.deepEqual([result?.verdict, result?.rule], ['partial', 'new'], JSON.stringify(result))
    assert.match(result.sentence, /3 of 4 checks/)
    const site = await until(async () => vscode.languages.getDiagnostics(doc.uri).find(d => d.source === 'Box'), 'No runtime warning')
    assert.equal(site.range.start.line, 7)
    const digest = await execute('box.approveRule')
    assert.match(digest, /^[a-f0-9]{64}$/)
    const file = vscode.Uri.file(path.join(folder, 'approved.json'))
    await execute('box.exportApprovals', file)
    assert.equal(JSON.parse(await fs.readFile(file.fsPath, 'utf8')).rules[0].digest, digest)
    // An agent can use the exported decision verbatim, including after the project moves.
    const project = await fs.mkdtemp(path.join(os.tmpdir(), 'Box review '))
    try {
      for (const name of ['package.blood', 'pages.blood', 'approved.json'])
        await fs.copyFile(path.join(folder, name), path.join(project, name))
      const cli = path.join(ext.extensionPath, 'box/tool/bin/box')
      const review = (expected: number) => {
        const result = spawnSync(cli, ['contracts', '.', '--require-reviewed', 'approved.json', '--json'],
          {cwd: project, encoding: 'utf8', timeout: 15_000, env: {...process.env, BOX_BLOOD: path.join(project, 'absent')}})
        assert.equal(result.status, expected, result.stderr)
        const report = JSON.parse(result.stdout)
        assert.equal(report.format, 'box-contracts-1')
        assert.equal(report.proof, false)
        assert.equal(report.review.passed, expected === 0)
        return report
      }
      assert.equal(review(0).functions[0].promise.digest, digest)
      await fs.writeFile(path.join(project, 'pages.blood'), text.replace('requires size > 0', 'requires size > 1'))
      assert.equal(review(1).approvals[0].standing, 'changed')
    } finally { await fs.rm(project, {recursive: true, force: true}) }
    await execute('box.forgetRule')
    await verify(doc, 'box', 'pages.count')
    // A production caller cannot approve a matching contract by passing the test-only argument.
    let ended = false
    const approval = execute('box.importApprovals', file, ['pages.count']).then(result => { ended = true; return result })
    await until(async () => { await execute('workbench.action.closeQuickOpen'); return ended }, 'Review picker stayed open')
    assert.equal(await approval, undefined)
    assert.equal((await verify(doc, 'box', 'pages.count')).rule, 'new')
    assert.equal(await execute('box.approveRule'), digest)
    assert.equal(await fs.readFile(doc.fileName, 'utf8'), text)
    console.log('Verified a live Blood package, its runtime warning and approval boundary.')
  }
  await fs.writeFile(path.join(folder, 'success'), 'OK')
}
