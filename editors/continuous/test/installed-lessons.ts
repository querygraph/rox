// Run inside the installed VSIX, in a fresh profile with an empty folder.
import assert from 'node:assert/strict'
import {execFileSync} from 'node:child_process'
import fs from 'node:fs/promises'
import path from 'node:path'
import * as vscode from 'vscode'
import {changed, command, ids, lessons, walkthroughs} from '../lessons.ts'
import type {Step} from '../lessons.ts'

async function until(test: () => boolean) {
  for (let i = 0; !test() && i < 100; i++) await new Promise(done => setTimeout(done, 50))
  assert(test())
}

export async function run() {
  const extension = vscode.extensions.getExtension('querygraph.rox')
  assert(extension && vscode.workspace.isTrusted)
  assert.deepEqual((await extension.activate()).failed, [])
  assert.deepEqual(extension.packageJSON.contributes.walkthroughs, walkthroughs())
  const log: string[] = []
  if (process.env.ROX_TEST_LESSONS === 'setup' || !extension.packageJSON.version.includes('-')) {
    const root = extension.extensionPath
    const read = (file: string) => fs.readFile(path.join(root, file), 'utf8')
    const record = JSON.parse(await read('rox/sources.json'))
    assert.equal(record.platform, process.platform + '-' + process.arch)
    assert.equal(record.version, extension.packageJSON.version)
    const {bundled} = require(path.join(root, 'lessons/lesson-run.js'))
    const {setup, sections, selectClang} = require(path.join(root, 'lessons/lesson-setup.js'))
    const config = vscode.workspace.getConfiguration('lox')
    const settings = {clang: config.get('clang'), libclang: config.get('libclang')}
    if (process.env.ROX_TEST_APPLE_CLANG === '1') assert.deepEqual(settings, {
      clang: '/Library/Developer/CommandLineTools/usr/bin/clang++', libclang: '/Library/Developer/CommandLineTools/usr/lib'
    })
    const tools = bundled(root, settings)
    const cli = execFileSync(tools.rox, ['--version'], {encoding: 'utf8', timeout: 15_000}).trim()
    assert.equal(cli, 'rox ' + record.version)
    const vox = execFileSync(tools.vox, ['--version'], {encoding: 'utf8', timeout: 15_000}).trim()
    assert.equal(vox, 'vox ' + record.versions.vox + ' (' + record.revisions.vox.slice(0, 12) + ')')
    const install = await read('INSTALL.md')
    for (const heading of Object.values(sections)) assert.ok(install.includes('\n## ' + heading + '\n'))
    assert.ok(install.includes('/tag/v' + record.version))
    assert.ok((await read('lessons/examples/cpp/rox.toml')).includes('target = "' + tools.target + '"'))
    const issues = await setup(tools)
    assert.deepEqual(issues, {rust: [], oxcaml: [], blood: [], cpp: []}, JSON.stringify(issues))
    log.push(cli + ' · ' + record.platform + ' · VS Code ' + vscode.version)
    log.push(vox + ' · vox claims and rat claims available')
    const clang = await selectClang(tools)
    assert.ok(!clang.problem, clang.problem)
    log.push('Setup passed for ' + ids.join(', ') + ' with ' + clang.compiler + ' and ' + clang.libclang)
    if (process.env.ROX_TEST_LESSONS === 'setup') {
      await fs.writeFile(process.env.ROX_TEST_RECEIPT!, log.join('\n') + '\n', {flag: 'wx'})
      return
    }
  }
  for (const id of ids) {
    const l = lessons[id]
    async function act(step: Step) {
      const start = Date.now()
      const value = await vscode.commands.executeCommand<any>(command(id, step))
      if (value?.error) throw Error([...log, id + ' ' + step + ' failed · ' + value.error].join('\n'))
      log.push([id, step, value?.verdict || value, (Date.now() - start) + 'ms'].join(' '))
      return value
    }
    assert.equal(await act('open'), id)
    const editor = vscode.window.activeTextEditor!
    const doc = editor.document
    assert.equal(doc.languageId, id === 'oxcaml' ? 'ocaml' : id)
    assert.ok(doc.fileName.endsWith('/draft/' + l.file))
    const saved = () => fs.readFile(doc.fileName, 'utf8')
    const original = await saved()
    const marked = () => vscode.languages.getDiagnostics(doc.uri).some(d => d.source === l.engine)
    assert.equal(doc.getText(), original)
    assert.equal(doc.isDirty, false)
    if (id === 'rust') {
      // A user edit must never get replaced or executed by a command link.
      assert(await editor.edit(e => e.insert(new vscode.Position(0, 0), '// user edit\n')))
      assert.equal(await act('prove'), undefined)
      assert.equal(doc.getText(), '// user edit\n' + original)
      assert(await editor.edit(e => e.delete(new vscode.Range(0, 0, 1, 0))))
    }
    const proved = await act('prove')
    assert.equal(proved?.verdict, 'proved', id + ' original proof')
    assert.equal(await act('change'), 'change')
    assert.equal(doc.getText(), changed(l, original))
    assert(doc.isDirty)
    assert.equal(await saved(), original)
    const failure = await act('witness')
    assert.equal(failure?.verdict, id === 'rust' ? 'panic' : 'refuted', id + ' witness')
    assert(failure.facts.length >= 2)
    log.push(JSON.stringify(failure.facts))
    await until(marked)
    assert.equal(await act('repair'), 'repair')
    assert.equal(doc.getText(), original)
    await until(() => !marked())
    assert.equal(await saved(), original)
    const again = await act('replay')
    assert.equal(again?.verdict, 'proved', id + ' replay')
    assert.equal(again.statement, proved.statement)
    assert.deepEqual(again.given, proved.given)
    if (id === 'blood') {
      const extra = await vscode.commands.executeCommand<any>('rox.lesson.blood.reserved')
      if (extra?.error) throw Error('blood reserved failed · ' + extra.error)
      assert.equal(extra?.verdict, 'unknown')
      assert.match(extra.explanation, /starts_with/)
      log.push('reserved · ' + extra.explanation)
    }
    assert.equal(await saved(), original)
  }
  await fs.writeFile(process.env.ROX_TEST_RECEIPT!, log.join('\n') + '\n', {flag: 'wx'})
}
