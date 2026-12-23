// Try extensions in a real VS Code, all at the same time. Each has its own profile, which is thrown away. Set CODE for another VS Code.
import {execFile, execFileSync} from 'node:child_process'
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import {manifest} from '../manifest.ts'
import {compile} from './compile.ts'

/** Fills a folder with an extension, and returns the script that tests it inside VS Code. */
export type Maker = (folder: string) => string

const toyFolder = path.join(import.meta.dirname, '../test/toy')

function code() {
  if (process.env.CODE) return process.env.CODE
  if (process.platform !== 'darwin') return 'code'
  const app = '/Applications/Visual Studio Code.app/Contents'
  return path.join(app, 'MacOS', execFileSync('plutil', ['-extract', 'CFBundleExecutable', 'raw', path.join(app, 'Info.plist')], {encoding: 'utf8'}).trim())
}

/** A VSIX, and the project whose host.ts tests it. */
export const packaged = (vsix: string, tests: string): Maker => folder => {
  execFileSync('unzip', ['-q', vsix, 'extension/*', '-d', path.dirname(folder)])
  const compiled = path.join(path.dirname(folder), 'tests')
  compile(tests, compiled)
  return path.join(compiled, 'host.js')
}

/** The core with a language that needs no prover. */
function toy(folder: string) {
  compile(toyFolder, folder)
  const made = manifest(JSON.parse(fs.readFileSync(path.join(toyFolder, 'manifest.json'), 'utf8')))
  fs.writeFileSync(path.join(folder, 'package.json'), JSON.stringify({...made, main: './test/toy/extension.js'}))
  fs.writeFileSync(path.join(folder, 'example.toy'), 'one = yes\n')
  // The tests are in the extension, because they share the adapter's module.
  return path.join(folder, 'test/toy/host.js')
}

async function attempt(name: string, make: Maker) {
  const profile = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), 'An editor ')))
  try {
    const [workspace, settings, target] = ['A project', 'user/User', 'extension'].map(each => path.join(profile, each))
    for (const each of [workspace, settings, target]) fs.mkdirSync(each, {recursive: true})
    const tests = make(target)
    // Otherwise it downloads an update into the cache that the person's own VS Code uses.
    fs.writeFileSync(path.join(settings, 'settings.json'), JSON.stringify({'update.mode': 'none', 'extensions.autoCheckUpdates': false}))
    const words = [`--user-data-dir=${path.join(profile, 'user')}`, `--extensions-dir=${path.join(profile, 'extensions')}`, '--disable-extensions',
      '--disable-workspace-trust', '--disable-gpu', '--skip-welcome', '--skip-release-notes', '--disable-telemetry',
      `--extensionDevelopmentPath=${target}`, `--extensionTestsPath=${tests}`, workspace]
    const [error, said] = await new Promise<[Error | null, string]>(done => execFile(code(), words, {timeout: 400000, maxBuffer: 1 << 28}, (error, out, err) => done([error, out + err])))
    const works = !error && fs.existsSync(path.join(workspace, 'success'))
    console.log(`${name}: ` + (works ? 'works in VS Code.' : 'FAILED\n' + said.slice(-3500)))
    return works
  } finally {
    fs.rmSync(profile, {recursive: true, force: true, maxRetries: 5, retryDelay: 200})
  }
}

/** Run those that the command line names, or all. `makers` maps a name to a function that fills a folder and returns the tests. */
export async function main(makers: Record<string, Maker>) {
  const all = Object.entries({toy, ...makers}), wanted = process.argv.slice(2)
  const works = await Promise.all(all.filter(([name]) => !wanted.length || wanted.includes(name)).map(each => attempt(...each)))
  process.exitCode = works.length && works.every(Boolean) ? 0 : 1
}

