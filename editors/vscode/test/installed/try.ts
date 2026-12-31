// node editors/vscode/test/installed/try.ts PATH.vsix [COMPILED_HOST.js]
// Use the VS Code CLI to install into a disposable profile, then start one real editor at a time.
// Set BOX_LIVE_BLOOD to an absolute path for the live Blood 0.0.25 check.
// Set ROX_TEST_JOINT=1 for a dedicated live Lox and Box proof run in the installed extension.
// Set ROX_TEST_LESSONS=1 for the four live walkthroughs or ROX_TEST_LESSONS=setup for a preflight.
// Set ROX_TEST_PROJECT to the mixed, Rust, OxCaml or conditional Blood example.
// Use ROX_LIVE_RAT for an external Rat with claims, ROX_TEST_RAT only for the test double.
// The optional compiled host lets a release tester run the same checks without installing TypeScript.
import assert from 'node:assert/strict'
import {execFileSync} from 'node:child_process'
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'

const app = '/Applications/Visual Studio Code.app/Contents'
const code = process.env.CODE_CLI || (process.platform === 'darwin' ? path.join(app, 'Resources/app/bin/code') : 'code')
const editor = process.env.CODE || (process.platform === 'darwin' ? path.join(app, 'MacOS', execFileSync('plutil',
  ['-extract', 'CFBundleExecutable', 'raw', path.join(app, 'Info.plist')], {encoding: 'utf8'}).trim()) : code)
if (!process.argv[2] || process.argv.length > 4) throw Error('Name the combined VSIX to install and optionally its compiled host test.')
const vsix = path.resolve(process.argv[2])
const host = process.argv[3] && path.resolve(process.argv[3])
const joint = process.env.ROX_TEST_JOINT === '1'
const lessons = ['1', 'setup'].includes(process.env.ROX_TEST_LESSONS || '')
const fixture = process.env.ROX_TEST_PROJECT
if (lessons && (joint || fixture)) throw Error('Run lessons separately with their own compiled test.')
if (joint && fixture) throw Error('Use separate profiles for the language and project tests.')
if (fixture && process.env.ROX_TEST_RAT && (process.env.ROX_LIVE_RAT || process.env.ROX_TEST_CASE !== 'editor'))
  throw Error('The client test needs only ROX_TEST_RAT and ROX_TEST_CASE=editor.')
if (fixture && !process.env.ROX_TEST_RAT && process.env.ROX_TEST_CASE)
  throw Error('Remove ROX_TEST_CASE for a live run.')
const temp = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), 'Rox install ')))
const words = ['--user-data-dir=' + path.join(temp, 'user'), '--extensions-dir=' + path.join(temp, 'extensions'), '--disable-telemetry']
try {
  const settings = path.join(temp, 'user/User'), tests = path.join(temp, 'tests')
  fs.mkdirSync(settings, {recursive: true})
  const apple = lessons && process.platform === 'darwin' && process.env.ROX_TEST_APPLE_CLANG === '1'
    ? {'lox.clang': '/Library/Developer/CommandLineTools/usr/bin/clang++', 'lox.libclang': '/Library/Developer/CommandLineTools/usr/lib'}
    : {}
  fs.writeFileSync(path.join(settings, 'settings.json'), JSON.stringify({
    'update.mode': 'none', 'extensions.autoCheckUpdates': false, 'extensions.autoUpdate': false, ...apple
  }))
  const cli = (...args: string[]) => execFileSync(code, [...words, ...args], {timeout: 120_000, encoding: 'utf8'})
  console.log(cli('--install-extension', vsix, '--force'))
  const listed = cli('--list-extensions', '--show-versions')
  const manifest = JSON.parse(execFileSync('unzip', ['-p', vsix, 'extension/package.json'], {encoding: 'utf8'}))
  assert(listed.split(/\r?\n/).includes('querygraph.rox@' + manifest.version), listed)
  console.log(listed)
  if (lessons && host) {
    fs.mkdirSync(path.join(tests, 'test'), {recursive: true})
    fs.copyFileSync(host, path.join(tests, 'test/installed-lessons.js'))
    fs.copyFileSync(path.join(path.dirname(host), '../lessons.js'), path.join(tests, 'lessons.js'))
  } else if (host) {
    fs.mkdirSync(tests)
    fs.copyFileSync(host, path.join(tests, 'host.js'))
  } else {
    const {compile} = await import('../../../core/dev/compile.ts')
    compile(joint || lessons ? path.resolve(import.meta.dirname, '../../../continuous') : import.meta.dirname, tests)
  }
  for (const name of fixture ? ['project-driver'] : joint ? ['joint-driver'] : lessons ? ['lesson-driver'] : ['test-driver', 'vox']) {
    const driver = path.join(temp, 'driver-' + name), project = path.join(temp, 'workspace-' + name)
    for (const dir of [driver, project]) fs.mkdirSync(dir)
    fs.writeFileSync(path.join(driver, 'package.json'), JSON.stringify({
      name, publisher: 'querygraph', version: '0.0.0', engines: {vscode: '^1.93.0'}, main: './driver.js', activationEvents: ['onStartupFinished']
    }))
    fs.writeFileSync(path.join(driver, 'driver.js'), 'exports.activate = () => {}')
    if (fixture) {
      const items = fs.existsSync(path.join(fixture, 'bridge')) ? ['bridge', 'words'] :
        fs.existsSync(path.join(fixture, 'postage')) ? ['postage'] :
          fs.existsSync(path.join(fixture, 'words')) ? ['words'] : ['Cargo.toml', 'src']
      for (const item of [...items, 'rox.toml'])
        fs.cpSync(path.join(fixture, item), path.join(project, item), {recursive: true})
      console.log('Project inputs', items)
      if (items.includes('bridge') && !process.env.ROX_TEST_RAT && process.env.LOX_TARGET) {
        const manifest = path.join(project, 'rox.toml')
        const content = fs.readFileSync(manifest, 'utf8')
        assert(!/^target\s*=/m.test(content), 'LOX_TARGET requires the example with no explicit target.')
        fs.writeFileSync(manifest, content.replace('engine = "lox"', 'engine = "lox"\ntarget = ' + JSON.stringify(process.env.LOX_TARGET)))
      }
    }
    const passes = fixture || (name === 'test-driver' && process.env.BOX_LIVE_BLOOD) ? ['first', 'reopen'] : ['first']
    for (const pass of passes) {
      const success = path.join(fixture ? temp : project, 'success')
      fs.rmSync(success, {force: true})
      const output = execFileSync(editor, [...words, '--disable-workspace-trust', '--disable-gpu', '--skip-welcome', '--skip-release-notes',
        '--extensionDevelopmentPath=' + driver, '--extensionTestsPath=' + path.join(tests, lessons ? 'test/installed-lessons.js' : 'host.js'), project],
      {timeout: lessons ? 1800_000 : fixture || joint ? 900_000 : 300_000, maxBuffer: 1 << 25, encoding: 'utf8',
        env: {...process.env, ROX_TEST_PASS: pass, ROX_TEST_RECEIPT: success}})
      if (!fs.existsSync(success)) throw Error(output.slice(-3000))
      if (lessons) console.log(fs.readFileSync(success, 'utf8'))
      const mode = fixture ? (process.env.ROX_TEST_RAT ? ' using simulated Rat records' : ' using Rat') : ''
      console.log('Installed build passed with ' + name + ' (' + pass + ')' + mode)
    }
  }
} finally {
  fs.rmSync(temp, {recursive: true, force: true, maxRetries: 5, retryDelay: 250})
}
