// Local Intel build only. Start with the exact tested ninth package and replace
// only explicitly named files. No installer, dependency resolver or network.
import assert from 'node:assert/strict'
import {execFileSync} from 'node:child_process'
import {createHash} from 'node:crypto'
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import {compile} from '../core/dev/compile.ts'
import {zip} from '../core/dev/zip.ts'
import {actions, command, guide, ids, lessons, sourceFiles, steps, walkthroughs} from './lessons.ts'

const base = '2e44bfc382615487834ed7ee58856659f307ceb26cacffb4112b891c02434654'
const version = '0.3.0-unirox.10'
const rat = 'c800fa4485d97d84e82ac01a5b54cc9e26f4b1ab'
const vox = '31b8f1a550fbd24b13712b1f8274599735cb19b5'
const blood = '217f3d817c46b9b8b750c227cd916ecf4a6f591a'
const grammar = '48e33f249e39f82e999f83854917348893a6bcbb'
const editor = import.meta.dirname, repo = path.resolve(editor, '../..')
const [ninth, tools, out] = process.argv.slice(2).map(x => path.resolve(x))
if (!ninth || !tools || !out || process.argv.length !== 5) throw Error('Expected build 9, local tool directory and output directory.')
const sha = (data: Buffer) => createHash('sha256').update(data).digest('hex')
// The Intel compiler-libs archive embeds its default bin and library
// directories even with BUILD_PATH_PREFIX_MAP. Follow the build 9 layout.
// Touch only these two complete strings in the private, unsigned build.
function portableVox(data: Buffer) {
  const prefix = Buffer.from(path.join(os.homedir(), '.opam/5.4.0+ox'))
  const neutral = Buffer.from('/opt/oxcaml'.padEnd(prefix.length, '/'))
  assert.equal(neutral.length, prefix.length)
  if (!data.includes(prefix)) return data
  for (const suffix of ['/bin', '/lib/ocaml']) {
    const pathBytes = Buffer.concat([prefix, Buffer.from(suffix + '\0')])
    const at = data.indexOf(pathBytes)
    assert.ok(at > 0 && at === data.lastIndexOf(pathBytes), 'Unexpected OxCaml directory record')
    neutral.copy(data, at)
  }
  assert.ok(!data.includes(prefix))
  return data
}
const json = (value: unknown) => JSON.stringify(value, null, 2) + '\n'
const git = (...args: string[]) => execFileSync('git', args, {cwd: repo, encoding: 'utf8'}).trim()
const revision = git('rev-parse', 'HEAD')
const dirty = git('status', '--porcelain', '--', 'editors/continuous', 'editors/vscode', 'editors/box/syntaxes', 'rox/src',
  'rox/examples', 'examples/lessons') !== ''
assert.equal(sha(fs.readFileSync(ninth)), base)
const work = fs.mkdtempSync(path.join(os.tmpdir(), 'rox-build-'))
try {
  const output = path.join(work, 'output'), folder = path.join(work, 'vsix'), root = path.join(folder, 'extension')
  compile(path.join(editor, 'tsconfig.lessons.json'), output)
  execFileSync('unzip', ['-q', ninth, '-d', folder])
  const get = (name: string) => fs.readFileSync(path.join(root, name), 'utf8')
  function put(name: string, data: string | Buffer, executable = false) {
    const file = path.join(root, name)
    fs.mkdirSync(path.dirname(file), {recursive: true})
    fs.writeFileSync(file, data)
    fs.chmodSync(file, executable ? 0o755 : 0o644)
  }
  const manifest = JSON.parse(get('package.json'))
  assert.equal(manifest.version, '0.3.0-unirox.9')
  const description = 'Private Intel Mac walkthroughs for Rust, OxCaml, Blood and C++. C++ covers only the reviewed FK::under comparison.'
  put('../extension.vsixmanifest', get('../extension.vsixmanifest').replace(manifest.version, version).replace(manifest.description, description))
  assert.ok(get('../extension.vsixmanifest').includes(description))
  Object.assign(manifest, {version, description, main: './lesson-main.js'})
  const c = manifest.contributes
  c.walkthroughs = walkthroughs()
  c.menus ??= {}
  c.menus.commandPalette ??= []
  function action(name: string, title: string, hide = false) {
    assert.ok(!c.commands.some((item: {command: string}) => item.command === name))
    c.commands.push({command: name, title, category: 'Rox'})
    if (hide) c.menus.commandPalette.push({command: name, when: 'false'})
  }
  action('rox.openLessons', 'Open Lessons…')
  action('rox.checkLessonSetup', 'Check Lesson Setup')
  action('rox.showLessonExamples', 'Show Four Examples')
  action('rox.lesson.blood.reserved', 'Try reserved', true)
  for (const id of ids) {
    const l = lessons[id]
    for (const file of sourceFiles(l)) {
      put('lessons/examples/' + id + '/' + file, fs.readFileSync(path.join(repo, 'examples/lessons', id, file)))
    }
    for (const step of steps) {
      action(command(id, step), l.language + ' · ' + actions(l)[step], true)
      const info = guide(l, step)
      const code = get('lessons/examples/' + id + '/' + l.file)
      const edited = ['witness', 'repair'].includes(step)
      const snippet = (edited ? code.replace(...l.edit) : code).trim()
      const fence = String.fromCharCode(96).repeat(3)
      put('lessons/steps/' + id + '-' + step + '.md', [
        '## ' + l.title, '', info.note, '', fence + (id === 'oxcaml' ? 'ocaml' : id),
        snippet, fence, '', '**' + l.engine + '** · ' + l.claim, '', l.scope, ''
      ].join('\n'))
    }
  }
  c.languages = [
    {id: 'blood', aliases: ['Blood'], extensions: ['.blood'], configuration: './syntaxes/blood.language-configuration.json'},
    {id: 'ocaml', aliases: ['OCaml', 'OxCaml'], extensions: ['.ml', '.mli']}
  ]
  c.grammars = c.languages.map(({id}: {id: string}) => ({language: id, scopeName: 'source.' + id, path: './syntaxes/' + id + '.tmLanguage.json'}))
  for (const file of ['blood.tmLanguage.json', 'blood.language-configuration.json'])
    put('syntaxes/' + file, fs.readFileSync(path.join(editor, '../box/syntaxes', file)))
  put('syntaxes/ocaml.tmLanguage.json', fs.readFileSync(path.join(editor, 'ocaml.tmLanguage.json')))
  put('package.json', json(manifest))
  put('lesson-main.js', [
    "'use strict'",
    "const base = require('./extension.js')",
    "const {activateLessons} = require('./lessons/lesson-editor.js')",
    'exports.activate = async context => {',
    '  const results = await base.activate(context)',
    '  activateLessons(context)',
    '  return results',
    '}', ''
  ].join('\n'))
  for (const file of ['lessons', 'lesson-editor', 'lesson-run', 'lesson-panel', 'lesson-setup'])
    put('lessons/' + file + '.js', fs.readFileSync(path.join(output, 'continuous', file + '.js')))
  for (const file of ['continuous', 'actions'])
    put('rox/' + file + '.js', fs.readFileSync(path.join(output, 'vscode', file + '.js')))
  const contents = JSON.parse(get('contents.json'))
  contents.version = version
  const parts = [...contents.tools, ...contents.parts]
  const part = (id: string) => parts.find(p => p.id === id)
  const local = (name: string) => fs.readFileSync(path.join(tools, name))
  assert.equal(sha(local('box-blood')), 'd4dd10e4aed24924af6d2d028fe69f70fb2fc3083005407e8e700685a54efa68')
  assert.match(local('box-blood.image').toString(), /^sha256:[0-9a-f]{64}\n$/)
  for (const [id, names] of Object.entries({rox: ['rox'], vox: ['vox'], rat: ['rat'], box: ['box-blood', 'box-blood.image'], lox: ['ftlc-project']})) {
    for (const file of names) {
      const data = file === 'vox' ? portableVox(local(file)) : local(file)
      put(id + '/tool/bin/' + file, data, !file.endsWith('.image'))
      part(id).program.files['tool/bin/' + file] = sha(data)
    }
  }
  part('rox').program.version = '0.2.1+' + revision.slice(0, 12) + (dirty ? '.local' : '')
  part('rat').program.version = '0.3.0+' + rat.slice(0, 12)
  part('vox').program.version = '0.8.0+darwin.' + vox.slice(0, 12) + '.linux.a2729aa223c2'
  const old = JSON.parse(get('rox/sources.json'))
  const {box, lox, rats, linuxVox} = old.inputs
  assert.equal(box, '47a0d583e7445e54c8aeae1457472baa2104ca2e')
  assert.equal(lox, '9555ea10f757a990957073bef18357438bad483e')
  put('rox/sources.json', json({
    version, preview: true, dirty, basePackageSha256: base, inputs: {
      integration: revision, rox: revision, rat, vox, linuxVox, box, lox, rats,
      boxBlood: blood, bloodGrammarAndRing: grammar, prover: '7a9b35fdb16b446a572df88a4da395751e292993'
    },
    purpose: description, editorInputs: 'Build 9 adapters and core. This revision replaces Rox actions and report review and adds four lessons.',
    lox: old.lox, ftlc: {version: old.ftlc.version, sha256: old.ftlc.sha256['ftlc-x64-linux']},
    linuxVox: old.linuxVox, boxAntt: old.boxAntt
  }))
  part('rox').program.files['sources.json'] = sha(fs.readFileSync(path.join(root, 'rox/sources.json')))
  for (const p of parts) for (const [file, digest] of Object.entries(p.program.files))
    assert.equal(sha(fs.readFileSync(path.join(root, p.id, file))), digest, p.id + '/' + file)
  put('contents.json', json(contents))
  const readme = get('README.md').split('\n')
  readme[2] = [
    '**Private Intel preview · ' + version + '**. Use a clean VS Code profile and a trusted local folder.',
    'Open **Rox → Check Lesson Setup**, then choose a walkthrough. **Rox → Open Lessons…** opens the same four.',
    'The lessons use disposable copies, the packaged Rat and an existing local Docker setup. They never need a Den account.',
    'Only the exact edited Rust example is run to reproduce its panic. Each lesson checks one claim. A tick records progress, never reviewer approval.',
    '',
    'For other projects configure the engines in Rat. Keep C++ to the reviewed example. With this Box avoid shorthand constant patterns and bindings in conditions.',
    'The Blood grammar and ring lesson are by Box, Apache-2.0. The small OCaml grammar is for lesson highlighting only.'
  ].join('\n')
  put('README.md', readme.join('\n'))
  const list = () => fs.readdirSync(folder, {recursive: true, encoding: 'utf8'}).sort()
    .filter(name => fs.statSync(path.join(folder, name)).isFile())
  const types = get('../[Content_Types].xml')
  const more = list().filter(name => name.startsWith('extension/') && !/\.(js|json|md)$/.test(name) && !types.includes('"/' + name + '"'))
  put('../[Content_Types].xml', types.replace('</Types>', more.map(name =>
    '<Override PartName="/' + name + '" ContentType="application/octet-stream"/>').join('') + '</Types>'))
  const files = list().map(name => {
    const p = path.join(folder, name)
    const data = fs.readFileSync(p)
    if (data.includes(Buffer.from(os.homedir() + '/'))) throw Error('Local home path in ' + name)
    return {name, data, program: Boolean(fs.statSync(p).mode & 0o111)}
  })
  const data = zip(files)
  const name = 'rox-' + version + '-darwin-x64.vsix'
  fs.mkdirSync(out, {recursive: true})
  const checksum = sha(data) + '  ' + name + '\n'
  fs.writeFileSync(path.join(out, name), data, {flag: 'wx'})
  fs.writeFileSync(path.join(out, name + '.sha256'), checksum, {flag: 'wx'})
  console.log(checksum.trim(), dirty ? '(working copy)' : '(clean source)')
} finally {
  fs.rmSync(work, {recursive: true, force: true})
}
