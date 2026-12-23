'use strict'

// Try extensions in a real VS Code, all at the same time. Each has its own profile, which is thrown away. Set CODE for another VS Code.
const {execFile, execFileSync} = require('node:child_process')
const fs = require('node:fs')
const os = require('node:os')
const path = require('node:path')
const {manifest} = require('../manifest')

const core = path.join(__dirname, '..')

function code() {
  if (process.env.CODE) return process.env.CODE
  if (process.platform !== 'darwin') return 'code'
  const app = '/Applications/Visual Studio Code.app/Contents'
  return path.join(app, 'MacOS', execFileSync('plutil', ['-extract', 'CFBundleExecutable', 'raw', path.join(app, 'Info.plist')], {encoding: 'utf8'}).trim())
}

/** A VSIX, and the script that tests it inside VS Code. */
const packaged = (vsix, tests) => folder => {
  execFileSync('unzip', ['-q', vsix, 'extension/*', '-d', path.dirname(folder)])
  return tests
}

/** The core with a language that needs no prover. */
function toy(folder) {
  fs.cpSync(core, path.join(folder, 'core'), {recursive: true, filter: from => !['test', 'dev'].includes(path.relative(core, from))})
  fs.copyFileSync(path.join(core, 'test/toy/adapter.js'), path.join(folder, 'adapter.js'))
  fs.writeFileSync(path.join(folder, 'extension.js'), "const adapter = require('./adapter')\nmodule.exports = {activate: context => require('./core/editor').install(context, adapter)}\n")
  fs.writeFileSync(path.join(folder, 'package.json'), JSON.stringify(manifest(require('../test/toy/manifest.json'))))
  // The tests share the adapter's module, so they look for it in the extension.
  return path.join(core, 'test/toy/host.js')
}

async function attempt(name, make) {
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
    const [error, said] = await new Promise(done => execFile(code(), words, {timeout: 400000, maxBuffer: 1 << 28}, (error, out, err) => done([error, out + err])))
    const works = !error && fs.existsSync(path.join(workspace, 'success'))
    console.log(`${name}: ` + (works ? 'works in VS Code.' : 'FAILED\n' + said.slice(-3500)))
    return works
  } finally {
    fs.rmSync(profile, {recursive: true, force: true, maxRetries: 5, retryDelay: 200})
  }
}

/** Run those that the command line names, or all. `makers` maps a name to a function that fills a folder and returns the tests. */
async function main(makers) {
  const all = Object.entries({toy, ...makers}), wanted = process.argv.slice(2)
  const works = await Promise.all(all.filter(([name]) => !wanted.length || wanted.includes(name)).map(each => attempt(...each)))
  process.exitCode = works.length && works.every(Boolean) ? 0 : 1
}

module.exports = {main, packaged}
