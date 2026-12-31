import assert from 'node:assert/strict'
import path from 'node:path'
import {test} from 'node:test'
import {actions} from '../../vscode/actions.ts'
import {ids, lessons, sourceFiles, steps} from '../lessons.ts'
import {lessonPicker, sections} from '../lesson-setup.ts'
import {checkVoxProtocol, examples, lessonCommands, metadata, read, root, version} from '../release-editor.ts'

test('cross-builds reject a standalone Vox or an incomplete claims interface', () => {
  const formats = ['engine-request-1', 'engine-claims-1', 'engine-run-1']
  const revision = 'a'.repeat(40)
  const binary = (values: string[]) => Buffer.from(['vox 0.8.0', revision.slice(0, 12), 'claims', ...values].join('\0'))
  assert.doesNotThrow(() => checkVoxProtocol(binary(formats), revision))
  assert.throws(() => checkVoxProtocol(binary(formats), 'b'.repeat(40)), /commit stamp/)
  assert.throws(() => checkVoxProtocol(binary([]), revision), /vox claims/)
  for (const missing of formats) {
    assert.throws(() => checkVoxProtocol(binary(formats.filter(value => value !== missing)), revision), new RegExp(missing))
  }
})

test('the setup picker distinguishes ready lessons from a language missing a tool', () => {
  const all = {rust: [], oxcaml: [], blood: [], cpp: []}
  const ready = lessonPicker(all)
  assert.equal(ready.placeHolder, 'Choose a lesson to open its walkthrough')
  assert.deepEqual(ready.choices.map(item => item.label), ['Rust', 'OxCaml', 'Blood', 'C++'])
  for (const choice of ready.choices) assert.equal(choice.description, 'Local tools found')
  const mixed = lessonPicker({...all, cpp: [{section: 'cpp', message: 'Find libclang.'}]})
  assert.match(mixed.placeHolder, /setup instructions/)
  assert.deepEqual(mixed.choices.slice(0, 3), ready.choices.slice(0, 3))
  assert.equal(mixed.choices[3].description, 'Setup needed')
  assert.equal(mixed.choices[3].detail, 'Find libclang.')
})

test('installation text is common to the guide and every setup destination', () => {
  const install = read(path.join(root, 'INSTALL.md'))
  const guide = read(path.join(root, 'GUIDE.md'))
  assert.equal(guide.split(install).length, 2)
  assert.equal(metadata(path.join(root, 'editors/vscode/package.json')).version, version)
  assert.ok(install.includes('/tag/v' + version))
  for (const title of Object.values(sections)) {
    assert.equal(install.split('\n## ' + title + '\n').length, 2)
    assert.ok(install.includes('](#' + title.toLowerCase().replaceAll('+', '').replaceAll(' ', '-') + ')'), title)
  }
  for (const text of [install, guide, read(path.join(root, 'editors/continuous/EXTENSION.md')), read(path.join(root, 'examples/lessons/README.md'))]) {
    assert.doesNotMatch(text, /private (?:Intel|preview)|build 10|0\.3\.0-unirox|box-blood\.image|\/Users\//i)
  }
})

test('the download describes the four edits and links to the example source files', () => {
  const text = read(path.join(root, 'examples/lessons/README.md'))
  const project = examples(false)
  assert.ok(text.includes('Rox ' + version))
  for (const id of ids) {
    const {file, claim, edit} = lessons[id]
    assert.ok(text.includes('](' + id + '/' + file + ')'), file)
    assert.ok(text.includes('`' + claim + '`'), claim)
    assert.ok(text.includes(edit.map(s => '`' + s + '`').join(' to ')), id)
    assert.ok(project.get(id + '/' + file)?.includes(edit[0]), file)
  }
  for (const [, link] of text.matchAll(/\]\((?!https:)([^)]+)\)/g)) assert.ok(project.has(link), link)
  assert.ok(text.includes('cpp-apple-silicon.toml'))
  assert.ok(text.includes('aarch64-macos'))
})

test('the release offers setup commands and only the reviewed C++ lesson', () => {
  const commands: {command: string, title: string}[] = []
  const menus = {commandPalette: [] as {command: string, when: string}[]}
  const additions = lessonCommands({commands, menus})
  assert.deepEqual(additions.walkthroughs.map(w => w.steps.length), ids.map(() => steps.length))
  assert.equal(menus.commandPalette.length, ids.length * steps.length + 1)
  const exposed = commands.filter(item => !menus.commandPalette.some(h => h.command === item.command)).map(c => c.command)
  assert.deepEqual(exposed, ['rox.openLessons', 'rox.checkLessonSetup', 'rox.lessonInstallation', 'rox.bloodInstallCommand', 'rox.showLessonExamples'])
  const selected = (file: string) => actions(file, commands).flatMap(group => group.choices.map(choice => choice.command))
  assert.equal(selected('key.cpp')[0], 'rox.lesson.cpp.open')
  assert.ok(!selected('lib.rs').includes('rox.lesson.cpp.open'))
  assert.throws(() => lessonCommands({commands, menus}), /Duplicate/)
})

test('the Apple silicon bundle uses the native FTLC target and the same proof inputs', () => {
  const x64 = examples(false), arm = examples(true)
  assert.deepEqual([...arm.keys()], ids.flatMap(id => sourceFiles(lessons[id]).map(file => id + '/' + file)))
  for (const [file, text] of x64) {
    assert.equal(arm.get(file), file === 'cpp/rox.toml' ? text.replace('x86_64-linux', 'aarch64-macos') : text)
  }
  assert.match(arm.get('cpp/rox.toml')!, /target = "aarch64-macos"/)
  assert.match(arm.get('rust/rox.toml')!, /target = "x86_64-linux"/)
})
