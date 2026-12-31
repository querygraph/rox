// Build the combined editor from its TypeScript sources. All inputs are
// local. The release archive includes the same core, Rat part and adapters.
import assert from 'node:assert/strict'
import {createHash} from 'node:crypto'
import fs from 'node:fs'
import path from 'node:path'
import {pathToFileURL} from 'node:url'
import {compile} from '../core/dev/compile.ts'
import {actions, command, guide, ids, lessons, sourceFiles, steps, walkthroughs} from './lessons.ts'
import {sections} from './lesson-setup.ts'

export const version = '0.3.0'
export const root = path.resolve(import.meta.dirname, '../..')
export const json = (data: unknown) => JSON.stringify(data, null, 2) + '\n'
export const sha256 = (data: string | Buffer) => createHash('sha256').update(data).digest('hex')
export const read = (name: string) => fs.readFileSync(name, 'utf8')
export const metadata = (name: string) => JSON.parse(read(name))

// Cross-builds cannot execute the target OCaml program. Reject standalone
// builds missing the protocol literals in Vox's command/claims.ml. The
// installed check and four real lessons still have to run on each host.
export function checkVoxProtocol(data: Buffer, revision: string) {
  for (const format of ['engine-request-1', 'engine-claims-1', 'engine-run-1']) {
    assert.ok(data.includes(format), 'Vox lacks ' + format + '. Supply a build with vox claims.')
  }
  assert.match(revision, /^[a-f0-9]{40}$/)
  assert.ok(data.includes(revision.slice(0, 12)), 'Vox lacks the requested commit stamp.')
}

export function write(name: string, data: Buffer | string) {
  fs.mkdirSync(path.dirname(name), {recursive: true})
  fs.writeFileSync(name, data, {flag: 'wx'})
}

export function files(folder: string) {
  return fs.readdirSync(folder, {recursive: true, withFileTypes: true}).filter(entry => entry.isFile())
    .map(entry => path.relative(folder, path.join(entry.parentPath, entry.name))).sort()
}

export function examples(arm: boolean) {
  const entries = new Map<string, string>()
  for (const id of ids) {
    for (const file of sourceFiles(lessons[id])) {
      const name = id + '/' + file
      let text = read(path.join(root, 'examples/lessons', name))
      if (arm && name === 'cpp/rox.toml') {
        assert.equal(text.split('target = "x86_64-linux"').length, 2)
        text = text.replace('target = "x86_64-linux"', 'target = "aarch64-macos"')
      }
      entries.set(name, text)
    }
  }
  return entries
}

type Action = {command: string, title: string, category?: string}
type Commands = {commands: Action[], menus: {commandPalette?: {command: string, when: string}[]}}

export function lessonCommands(c: Commands) {
  const palette = c.menus.commandPalette ??= []
  const add = (key: string, title: string, hide = false) => {
    assert.ok(!c.commands.some(item => item.command === key), 'Duplicate command ' + key)
    c.commands.push({command: key, title, category: 'Rox'})
    if (hide) palette.push({command: key, when: 'false'})
  }
  add('rox.openLessons', 'Open Lessons…')
  add('rox.checkLessonSetup', 'Check Lesson Setup')
  add('rox.lessonInstallation', 'Install the Four Toolchains')
  add('rox.bloodInstallCommand', 'Show Blood Install Command')
  add('rox.showLessonExamples', 'Show Four Examples')
  add('rox.lesson.blood.reserved', 'Try reserved', true)
  for (const id of ids) {
    const l = lessons[id]
    for (const step of steps) add(command(id, step), l.language + ' · ' + actions(l)[step], true)
  }
  const languages = [
    {id: 'blood', aliases: ['Blood'], extensions: ['.blood'], configuration: './syntaxes/blood.language-configuration.json'},
    {id: 'ocaml', aliases: ['OCaml', 'OxCaml'], extensions: ['.ml', '.mli']}
  ]
  const grammars = languages.map(({id}) => ({language: id, scopeName: 'source.' + id, path: './syntaxes/' + id + '.tmLanguage.json'}))
  return {languages, grammars, walkthroughs: walkthroughs()}
}

// C++ is a project lesson and a checked companion in Box. The general
// Lox commands would offer proofs outside the one reviewed translation.
const cpp = {
  id: 'lox', name: 'C++',
  settings: Object.fromEntries([
    ['clang', 'Absolute path to clang++ used to read the C++ lesson.'],
    ['libclang', 'Absolute path to the matching libclang file or its containing folder.']
  ].map(([key, description]) => ['lox.' + key, {type: 'string', scope: 'machine', default: '', description}]))
}

const entry = `import type {ExtensionContext} from 'vscode'
import {installAll} from './core/editor.ts'
import {adapter as rox} from './rox/adapter.ts'
import {adapter as vox} from './vox/adapter.ts'
import {adapter as box} from './box/adapter.ts'
import {part as rat} from './rat/part.ts'
import {activateLessons} from './lessons/lesson-editor.ts'

export async function activate(context: ExtensionContext) {
  const failed = await installAll(context, [rox, vox, box], {vox: 'querygraph.vox', box: 'querygraph.box'}, [rat])
  activateLessons(context)
  return {failed}
}
`

// Stage only the source files that belong to the combined editor. Keep
// tooling, package directories, build logs and standalone hosts out.
export function sources(parts: string, dir: string) {
  const adapters = {
    core: path.join(parts, 'grotto/editors/core'),
    rat: path.join(parts, 'grotto/editors/rat'),
    vox: path.join(parts, 'vox/editors/vscode'),
    rox: path.join(root, 'editors/vscode'),
    box: path.join(root, 'editors/box'),
    lessons: import.meta.dirname
  }
  for (const [id, folder] of Object.entries(adapters)) {
    for (const name of fs.readdirSync(folder).sort()) {
      if (id === 'lessons' ? !/^lessons?(?:-\w+)?\.ts$/.test(name)
        : !/^(?:[\w-]+\.ts|manifest\.json|tsconfig\.base\.json)$/.test(name) || ['extension.ts', 'build.ts'].includes(name)) continue
      write(path.join(dir, id, name), fs.readFileSync(path.join(folder, name)))
    }
  }
  write(path.join(dir, 'extension.ts'), entry)
  write(path.join(dir, 'tsconfig.json'), json({
    extends: './core/tsconfig.base.json', compilerOptions: {module: 'commonjs', rootDir: '.', removeComments: true},
    files: ['extension.ts']
  }))
}

export async function buildEditor(parts: string, work: string, arm: boolean) {
  const src = path.join(work, 'src')
  const output = path.join(work, 'output')
  sources(parts, src)
  const tools = ['rox', 'vox', 'box'].map(id => metadata(path.join(src, id, 'manifest.json')))
  const {manifest} = await import(pathToFileURL(path.join(src, 'core/manifest.ts')).href)
  const made = manifest({
    id: 'rox', name: 'Rox', publisher: 'querygraph', version, license: 'Apache-2.0',
    displayName: 'Rox for Rust, OxCaml, Blood and C++',
    description: 'Prove a claim, see what an edit breaks and replay the proof with Rat. C++ covers the FK::under example.',
    repository: {type: 'git', url: 'https://github.com/querygraph/rox.git'}
  }, tools, [metadata(path.join(src, 'rat/manifest.json')), cpp])
  Object.assign(made.contributes, lessonCommands(made.contributes))
  Object.assign(made, {files: [...new Set([...made.files, 'lessons', 'syntaxes', 'INSTALL.md', 'contents.json', 'LICENSE.txt', 'NOTICE.txt', 'THIRD-PARTY-RUST.txt'])]})
  assert.equal(tools[0].version, version)
  // Each adapter imports ./core. Let TypeScript resolve one shared source
  // and forward each compiled import to the same runtime instance.
  for (const id of ['rox', 'vox', 'box']) fs.symlinkSync('../core', path.join(src, id, 'core'))
  fs.symlinkSync(path.join(root, 'editors/node_modules'), path.join(src, 'node_modules'))
  compile(src, output)
  for (const id of ['rox', 'vox', 'box']) {
    for (const name of files(path.join(output, id, 'core'))) {
      const core = 'core/' + name
      assert.ok(fs.existsSync(path.join(output, core)), 'Missing core output ' + core)
      fs.writeFileSync(path.join(output, id, core), "module.exports = require('../../" + core + "')\n")
    }
  }
  const put = (name: string, data: string | Buffer) => write(path.join(output, name), data)
  put('package.json', json(made))
  const chapter = read(path.join(root, 'INSTALL.md'))
  for (const title of Object.values(sections)) assert.ok(chapter.split('\n').includes('## ' + title), 'Missing installation section ' + title)
  assert.ok(read(path.join(root, 'GUIDE.md')).includes(chapter.trimEnd() + '\n'))
  put('INSTALL.md', chapter)
  put('README.md', read(path.join(import.meta.dirname, 'EXTENSION.md')))
  for (const [name, text] of examples(arm)) put('lessons/examples/' + name, text)
  for (const id of ids) {
    const l = lessons[id]
    const source = read(path.join(output, 'lessons/examples', id, l.file))
    for (const step of steps) {
      const snippet = (['witness', 'repair'].includes(step) ? source.replace(...l.edit) : source).trim()
      const fence = String.fromCharCode(96).repeat(3)
      put('lessons/steps/' + id + '-' + step + '.md', [
        '## ' + l.title, '', guide(l, step).note, '', fence + (id === 'oxcaml' ? 'ocaml' : id),
        snippet, fence, '', '**' + l.engine + '** · ' + l.claim, '', l.scope, ''
      ].join('\n'))
    }
  }
  for (const file of ['blood.tmLanguage.json', 'blood.language-configuration.json'])
    put('syntaxes/' + file, fs.readFileSync(path.join(root, 'editors/box/syntaxes', file)))
  put('syntaxes/ocaml.tmLanguage.json', fs.readFileSync(path.join(import.meta.dirname, 'ocaml.tmLanguage.json')))
  const copy = (folder: string, prefix: string) => {
    for (const file of files(folder)) put(prefix + '/' + file, fs.readFileSync(path.join(folder, file)))
  }
  copy(path.join(root, 'editors/vscode/example'), 'rox/example')
  copy(path.join(parts, 'vox/editors/vscode/example'), 'vox/example')
  for (const name of fs.readdirSync(path.join(parts, 'vox/aurox')).sort().filter(n => /^dune|\.mli?$/.test(n))) {
    const file = fs.realpathSync(path.join(parts, 'vox/aurox', name))
    assert.ok(file.startsWith(path.join(parts, 'vox') + '/'))
    put('vox/example/aurox/' + name, fs.readFileSync(file))
  }
  for (const file of sourceFiles(lessons.cpp).filter(file => file !== 'rox.toml'))
    put('box/example/' + file, fs.readFileSync(path.join(output, 'lessons/examples/cpp', file)))
  return {made, output}
}
