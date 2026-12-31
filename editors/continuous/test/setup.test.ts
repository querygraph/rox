import assert from 'node:assert/strict'
import path from 'node:path'
import {test} from 'node:test'
import {bloodProgram, preparedBlood} from '../../box/blood.ts'
import {bundled, engines} from '../lesson-run.ts'
import {ids} from '../lessons.ts'
import {bloodInstallCommand, setup} from '../lesson-setup.ts'
import type {LocalTools} from '../lesson-setup.ts'

const home = '/home/a user'
const intel = 'darwin-x64'
const programs = bundled('/bundle', {}, intel, home, () => true)
const localSocket = 'unix:///tmp/lesson-docker.sock'
const ready = {rust: [], oxcaml: [], blood: [], cpp: []}

function machine(system = intel, p = programs) {
  const absent = new Set<string>()
  const calls: string[][] = []
  const tools: LocalTools = {
    system,
    available: async file => !file.endsWith('/lib') && !absent.has(file),
    probe: async (exe, ...args) => {
      calls.push([exe, ...args])
      if (absent.has(exe)) return ''
      if (exe === p.rat) return 'Usage: rat claims [OPTIONS] --out <DIR> <OPERATION> <PROJECT>'
      if (exe === p.vox) return 'SYNOPSIS\n       vox claims --out=DIR REQUEST.json'
      if (exe === path.join(p.oxbin, 'ocamlopt')) return '5.4.0+ox'
      if (exe === p.blood) return 'blood 0.0.25 (local build)'
      if (exe === p.compiler) return 'Apple clang version 17.0.0'
      if (exe === 'rustc') return 'rustc 1.100.1'
      if (exe !== 'docker') return ''
      if (args[0] === 'context') return localSocket
      if (args[0] !== '--host' || args[1] !== localSocket) throw Error('unexpected Docker endpoint')
      if (args[2] === 'info') return '29.8.1'
      if (args[2] !== 'image' || args[3] !== 'inspect') throw Error('unexpected Docker action')
      return absent.has(args.at(-1)!) ? '' : 'linux amd64'
    }
  }
  return {tools, absent, calls}
}

test('the four setup checks inspect local tools without starting a proof or pulling an image', async () => {
  const {tools, calls} = machine()
  assert.deepEqual(await setup(programs, tools), ready)
  assert.equal(calls.filter(call => call.includes('image')).length, 1) // Rattle only
  assert.deepEqual(calls.filter(([name]) => name === programs.blood), [[preparedBlood(home), '--version']])
  assert.deepEqual(calls.filter(([name]) => name === programs.rat || name === programs.vox), [
    [programs.rat, 'claims', '--help'], [programs.vox, 'claims', '--help=plain']
  ])
  assert.ok(calls.every(([name]) => ['docker', 'rustc', programs.rat, programs.vox, programs.blood, programs.compiler, path.join(programs.oxbin, 'ocamlopt')].includes(name)))
})

test('a standalone build without project claims is never ready, even at the expected version', async () => {
  for (const [tool, needs] of [[programs.rat, ids], [programs.vox, ['oxcaml']]] as const) {
    for (const response of ['', 'vox 0.8.1', 'rat 0.3.0', 'Usage: vox [--help] COMMAND …', 'list claims']) {
      const {tools} = machine()
      const probe = tools.probe
      tools.probe = (exe, ...args) => exe === tool ? Promise.resolve(response) : probe(exe, ...args)
      const report = await setup(programs, tools)
      assert.deepEqual(ids.filter(id => report[id].length), needs)
      for (const id of needs) {
        assert.deepEqual(report[id].map(issue => issue.section), ['extension'])
        assert.match(report[id][0].message, /claims.*Reinstall Rox/)
      }
    }
  }
})

test('a missing tool takes just the affected lessons to its installation section', async () => {
  for (const [file, section, needs] of [
    ['rustc', 'rust', ['rust']],
    ['rox-rattle:b7665f92a83a8442', 'rust', ['rust']],
    [path.join(programs.oxbin, 'ocamlopt'), 'oxcaml', ['oxcaml']],
    [programs.blood, 'blood', ['blood', 'cpp']],
    [programs.installer, 'extension', ['blood', 'cpp']],
    [programs.antt, 'extension', ['oxcaml', 'blood', 'cpp']],
    [programs.vox, 'extension', ['oxcaml']],
    [programs.compiler, 'cpp', ['cpp']],
    [path.join(programs.libclang, 'libclang.dylib'), 'cpp', ['cpp']],
    [path.join(path.dirname(programs.ftlc), 'ftlc'), 'extension', ['cpp']],
    [path.join(path.dirname(programs.ftlc), 'ftlc-x64-linux'), 'extension', ['cpp']],
    [programs.rat, 'extension', ids]
  ] as const) {
    const {tools, absent} = machine()
    absent.add(file)
    const report = await setup(programs, tools)
    assert.deepEqual(ids.filter(id => report[id].length), needs, file)
    for (const id of needs) assert.deepEqual(report[id].map(issue => issue.section), [section])
  }
})

test('a remote or stopped engine cannot launch the Blood probe', async () => {
  for (const endpoint of ['ssh://example.invalid', 'tcp://somewhere:9898', 'unix://relative', localSocket]) {
    const {tools, calls} = machine()
    tools.socket = endpoint
    const probe = tools.probe
    tools.probe = (exe, ...args) => args.includes('info') ? Promise.resolve('') : probe(exe, ...args)
    const report = await setup(programs, tools)
    for (const id of ids) assert.ok(report[id].some(issue => issue.section === 'docker'))
    assert.ok(calls.every(([name]) => name !== 'docker' && name !== programs.blood))
  }
})

test('setup reports the installed version and matches the complete Blood version token', async () => {
  for (const bad of ['blood 0.0.26 (other)', 'blood 0.0.250 (other)', 'blood 0.0.25-beta', '']) {
    const {tools} = machine()
    const probe = tools.probe
    tools.probe = (exe, ...args) => exe.endsWith('ocamlopt') ? Promise.resolve('5.4.0')
      : exe === programs.blood ? Promise.resolve(bad) : probe(exe, ...args)
    const report = await setup(programs, tools)
    assert.deepEqual(report.rust, [])
    assert.equal(report.oxcaml[0].section, 'oxcaml')
    assert.equal(report.cpp[0].section, 'blood')
    assert.deepEqual(report.cpp, report.blood)
    assert.ok(report.blood[0].message.includes(bad || 'did not report'))
  }
})

test('the editor and the lesson use the same launcher and machine settings', async () => {
  const override = {blood: '/my setup/blood', clang: '/clang++', libclang: '/some path/libclang.dylib'}
  for (const system of [intel, 'linux-x64', 'darwin-arm64']) {
    const p = bundled('/bundle', override, system, home, () => true)
    assert.equal(p.blood, bloodProgram(override.blood, system, home, () => true))
    assert.equal(p.blood, override.blood)
    assert.equal(p.compiler, override.clang)
    assert.equal(p.libclang, override.libclang)
    assert.deepEqual(await setup(p, machine(system, p).tools), ready)
    assert.equal(bloodProgram('', system, home, () => true), preparedBlood(home))
    assert.ok(engines(p).includes('BOX_BLOOD = ' + JSON.stringify(p.blood)))
  }
  assert.throws(() => bloodProgram('relative'), /absolute/)
  const invalid = bundled('/bundle', {blood: 'relative'}, intel, home)
  const {tools, calls} = machine()
  const report = await setup(invalid, tools)
  assert.deepEqual(report.rust, [])
  assert.match(report.blood[0].message, /absolute/)
  assert.ok(calls.every(([name]) => name !== 'relative'))
})

test('Linux and Apple silicon can use installed Blood and native FTLC', async () => {
  for (const system of ['linux-x64', 'darwin-arm64']) {
    const p = bundled('/bundle', {}, system, home, file => file.endsWith('/bin/blood'))
    assert.equal(p.blood, path.join(home, '.blood/bin/blood'))
    assert.equal(bloodProgram('', system, home, () => false), 'blood')
    assert.equal(p.ftlc, '/bundle/lox/tool/bin/ftlc')
    assert.equal(p.target, system === 'linux-x64' ? 'x86_64-linux' : 'aarch64-macos')
    const {tools, absent} = machine(system, p)
    absent.add(p.installer).add('/bundle/lox/tool/bin/ftlc-x64-linux')
    assert.deepEqual(await setup(p, tools), ready)
  }
})

test('the Intel installation command quotes the actual script location and never runs it', () => {
  assert.equal(bloodInstallCommand("/a b/O'Brien/$HOME/linux-blood.sh"),
    "bash '/a b/O'\\''Brien/$HOME/linux-blood.sh' prepare \"$HOME/Downloads/blood-0.0.25-linux-x86_64.tar.gz\"")
  assert.throws(() => bloodInstallCommand('not/absolute'))
  assert.throws(() => bloodInstallCommand('/a\nb'))
})
