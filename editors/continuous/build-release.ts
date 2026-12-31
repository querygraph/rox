// Assemble one 0.3.0 extension, without downloading or executing a prover.
// Use a clean source tree and the corresponding release inputs. See RELEASE.md.
import assert from 'node:assert/strict'
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import {pathToFileURL} from 'node:url'
import {buildEditor, checkVoxProtocol, files, json, metadata, read, root, sha256, version, write} from './release-editor.ts'

const [platform, partsArg, inputArg, revision, outArg] = process.argv.slice(2)
assert.ok(process.argv.length === 7 && ['darwin-x64', 'darwin-arm64', 'linux-x64'].includes(platform),
  'Expected PLATFORM EDITOR_SOURCES TOOL_INPUTS EDITOR_COMMIT OUTPUT')
assert.match(revision, /^[a-f0-9]{40}$/)
const [parts, input, out] = [partsArg, inputArg, outArg].map(arg => path.resolve(arg))
const intel = platform === 'darwin-x64', arm = platform === 'darwin-arm64'
const assets = path.join(input, 'assets')
const binary = (id: string) => id + '/tool/bin/' + id
const revisions = metadata(path.join(input, 'revisions.json'))
const versions = {rox: version, box: '0.1.0', lox: '0.1.1', rat: '0.3.0', vox: '0.8.0'}
const names = Object.keys(versions) as (keyof typeof versions)[]
for (const id of [...names, 'bloodLauncher', 'loxNotice', 'rats', 'core', 'voxEditor', 'grottoProver', 'boxVerdicts']) {
  assert.match(revisions[id], /^[a-f0-9]{40}$/, 'Missing source revision for ' + id)
}
const image = 'vox/tool/vox-antt-linux-amd64.tar.gz'
const ftlc = 'lox/tool/bin/ftlc'
const compiler = intel ? ftlc + '-x64-linux' : ftlc
const executables = [...names.map(binary), ftlc, ...(intel ? [compiler, 'box/tool/bin/linux-blood.sh', 'lox/tool/bin/ftlc-project'] : [])]
const required = [
  ...executables, image, 'LICENSE.txt', 'NOTICE.txt', 'THIRD-PARTY-RUST.txt', 'vox/THIRD-PARTY.txt',
  'lox/tool/FTLC-LICENSE.txt', 'lox/tool/docs/apache-2.0.txt', 'rox/GROTTO-LICENSE.txt', 'rat/OFL.txt',
  ...[...names, 'box/RATS', 'lox/RATS'].flatMap(id => ['LICENSE.txt', 'NOTICE.txt'].map(file => id + (id.endsWith('RATS') ? '-' : '/') + file))
].sort()
assert.deepEqual(files(assets), required, 'The files must match the intended platform, including all notices')
const checks = new Map<string, string>()
for (const line of read(path.join(input, 'SHA256SUMS')).trimEnd().split('\n')) {
  const entry = /^([a-f0-9]{64})  ([A-Za-z0-9._/-]+)$/.exec(line)
  assert.ok(entry && required.includes(entry[2]) && !checks.has(entry[2]), 'Invalid input digest or name')
  checks.set(entry[2], entry[1])
}
assert.equal(checks.size, required.length)
assert.equal(checks.get(image), '9eed10cb494f9a5b7b0c7551765ea4f341ee1efc4f582ee9faee5582cc852dc3')
assert.equal(checks.get(compiler), arm ? 'ad6154a6b9c12f1acf630baf93380d8ee3db23deed4c40e633043ec2fb453ada'
  : '7244508f1d3121e284c6c90a952976ba20c1e3168bf7337dc977af154bb9aa7c')
if (intel) assert.equal(checks.get(ftlc), sha256(read(path.join(import.meta.dirname, 'ftlc-intel.sh'))))

function architecture(file: string, data: Buffer) {
  if (intel && [ftlc, 'box/tool/bin/linux-blood.sh'].includes(file)) {
    assert.equal(data.subarray(0, 11).toString(), '#!/bin/bash')
  } else if (platform === 'linux-x64' || (intel && file === compiler)) {
    assert.equal(data.readUInt32BE(), 0x7f454c46, 'Expected ELF in ' + file)
    assert.equal(data[4], 2)
    assert.equal(data.readUInt16LE(18), 62, 'Expected x86-64 in ' + file)
  } else {
    assert.equal(data.readUInt32LE(), 0xfeedfacf, 'Expected Mach-O in ' + file)
    assert.equal(data.readUInt32LE(4), arm ? 0x0100000c : 0x01000007, 'Wrong architecture for ' + file)
  }
}

function inventory(folder: string) {
  return Object.fromEntries(files(folder).map(name => [name, sha256(fs.readFileSync(path.join(folder, name)))]))
}

const work = fs.mkdtempSync(path.join(os.tmpdir(), 'rox-package-'))
try {
  const {made, output} = await buildEditor(parts, work, arm)
  assert.equal(made.name, 'rox')
  assert.equal(made.version, version)
  assert.ok(!made.contributes.commands.some((c: {command: string}) => c.command.startsWith('lox.')))
  assert.equal(made.contributes.walkthroughs.length, 4)
  for (const name of required) {
    const bytes = fs.readFileSync(path.join(assets, name))
    assert.equal(sha256(bytes), checks.get(name), 'Input changed at ' + name)
    if (executables.includes(name)) architecture(name, bytes)
    if (name === binary('vox')) checkVoxProtocol(bytes, revisions.vox)
    write(path.join(output, name), bytes)
  }
  const provenance = {
    version, platform, editor: revision, revisions, versions, ftlc: {version: '0.4.24', sha256: checks.get(compiler)},
    blood: '0.0.25 for the lessons', cpp: 'FK::under and the supplied shift edit',
    sourceFiles: inventory(path.join(work, 'src'))
  }
  write(path.join(output, 'rox/sources.json'), json(provenance))
  const info = (id: keyof typeof versions) => {
    const commit = id === 'vox' ? revisions.voxEditor : id === 'rat' ? revisions.core : revision
    const contents = inventory(path.join(output, id))
    return {id, commit, program: {
      version: versions[id] + '+' + revisions[id].slice(0, 12), commit: revisions[id],
      files: Object.fromEntries(Object.entries(contents).filter(([key]) => !key.endsWith('.js')))
    }}
  }
  write(path.join(output, 'contents.json'), json({
    version, platform, core: revisions.core, tools: [info('rox'), info('vox'), info('box'), info('lox')], parts: [info('rat')]
  }))
  const all = Object.fromEntries(files(output).map(name => [name, path.join(output, name)]))
  for (const [name, file] of Object.entries(all)) {
    const data = fs.readFileSync(file)
    assert.ok(data.length, 'Empty file ' + name)
    for (const fragment of [os.homedir(), root, work, parts, input, '/var/folders/', '/.cache/unirox/']) {
      assert.ok(!data.includes(fragment), 'Build path in ' + name)
    }
    // The FTLC launcher recognizes the literal shell glob /Users/*.
    // Never allow an account name in its place, even on a different host.
    for (let at = data.indexOf('/Users/'); at >= 0; at = data.indexOf('/Users/', at + 7))
      assert.equal(data[at + 7], 42, 'Mac user directory in ' + name)
    if (name.endsWith('.js')) {
      for (const [, spec] of data.toString().matchAll(/require\(['"](\.[^'"]+)['"]\)/g)) {
        const target = path.posix.join(path.posix.dirname(name), spec)
        assert.ok(Object.hasOwn(all, target), 'Missing import ' + name + ' → ' + target)
      }
    }
    if (/\.(?:js|json|md)$/.test(name)) {
      assert.doesNotMatch(data.toString(), /0\.3\.0-unirox|private (?:Intel|preview)|build 10|box-blood\.image/i, 'Old setup text in ' + name)
    }
  }
  const {archive} = await import(pathToFileURL(path.join(parts, 'grotto/editors/core/dev/build.ts')).href)
  const destination = path.join(out, 'rox-' + version + '-' + platform + '.vsix')
  assert.ok(!fs.existsSync(destination), 'Choose a new output folder')
  const bundle = archive(made, all, executables, platform, out)
  assert.equal(bundle, destination)
  const sum = sha256(fs.readFileSync(bundle))
  write(bundle + '.sha256', sum + '  ' + path.basename(bundle) + '\n')
  write(bundle + '.files.json', json(inventory(output)))
  console.log(sum, bundle, Object.keys(all).length, 'files')
} finally {
  fs.rmSync(work, {recursive: true, force: true})
}
