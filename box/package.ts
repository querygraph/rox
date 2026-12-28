// From a verified shared VSIX, package its exact Box program, documentation and example for CLI users.
// node box/package.ts _build/continuous/rox-*.vsix
import assert from 'node:assert/strict'
import {execFileSync} from 'node:child_process'
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import {zip} from '../editors/core/dev/zip.ts'
import {hash} from '../editors/core/text.ts'

const here = import.meta.dirname
const own = (name: string) => fs.readFileSync(path.join(here, name))
const version = /^version = "([^"]+)"/m.exec(own('Cargo.toml').toString())![1]
const out = path.resolve(process.env.BOX_OUT || path.join(here, '../_build/box-' + version))
const archives = process.argv.slice(2)
if (!archives.length) throw Error('Name one or more verified Rox VSIX files.')
const made = new Set<string>(), sums: string[] = []
fs.mkdirSync(out, {recursive: true})
for (const archive of archives) {
  const get = (name: string) => execFileSync('unzip', ['-p', path.resolve(archive), 'extension/' + name], {maxBuffer: 64 << 20})
  const contents = JSON.parse(get('contents.json').toString())
  const {platform} = contents
  assert(['linux-x64', 'darwin-arm64', 'darwin-x64'].includes(platform) && !made.has(platform), 'Unknown or duplicate platform')
  made.add(platform)
  const box = contents.tools.find((tool: {id: string}) => tool.id === 'box')
  assert.equal(box.program.version.split('+')[0], version)
  const data = get('box/tool/bin/box')
  assert.equal(hash(data), box.program.files['tool/bin/box'])
  assert(!data.includes(os.homedir()), 'Local home folder in the binary')
  if (platform === 'linux-x64') {
    assert.equal(data.subarray(0, 6).toString('hex'), '7f454c460201')
    assert.equal(data.readUInt16LE(18), 62)
  } else {
    assert.equal(data.readUInt32LE(0), 0xfeedfacf)
    assert.equal(data.readUInt32LE(4), platform === 'darwin-arm64' ? 0x0100000c : 0x01000007)
  }
  if (platform === process.platform + '-' + process.arch) {
    const folder = fs.mkdtempSync(path.join(os.tmpdir(), 'Box packaging '))
    try {
      const binary = path.join(folder, 'box')
      fs.writeFileSync(binary, data, {mode: 0o755})
      assert.equal(execFileSync(binary, ['--version'], {encoding: 'utf8'}).trim(), 'box ' + version)
    } finally { fs.rmSync(folder, {recursive: true, force: true}) }
  }
  const prefix = 'box-' + version + '-' + platform
  const files = ['package.blood', 'pages.blood', 'pages_tests.blood', 'LICENSE']
  const proof = ['words/package.blood', 'words/words.blood', 'bridge/Spec.antt', 'bridge/Proof.antt', 'bridge/under.cpp']
  const bytes = zip([
    {name: prefix + '/bin/box', data, program: true},
    ...['LICENSE', 'NOTICE'].map(file => ({name: prefix + '/' + file, data: own('../' + file)})),
    ...['LICENSE', 'NOTICE'].map(file => {
      const name = 'RATS-' + file + '.txt'
      const data = get('box/' + name)
      assert.equal(hash(data), box.program.files[name])
      return {name: prefix + '/' + name, data}
    }),
    {name: prefix + '/README.md', data: own('README.md')},
    {name: prefix + '/antt/README.md', data: own('../box-antt/README.md')},
    ...proof.map(file => {
      const data = get('box/example/' + file)
      assert.deepEqual(data, own('../box-antt/examples/' + file))
      return {name: prefix + '/antt/examples/' + file, data}
    }),
    {name: prefix + '/dev/linux-blood.sh', data: own('dev/linux-blood.sh')},
    ...files.map(file => ({name: prefix + '/example/' + file, data: own('tests/samples/pages/' + file)}))
  ])
  const name = prefix + '.zip'
  fs.writeFileSync(path.join(out, name), bytes)
  sums.push(hash(bytes) + '  ' + name)
}
fs.writeFileSync(path.join(out, 'SHA256SUMS'), sums.sort().join('\n') + '\n')
console.log(sums.join('\n'))
