// Package only the inputs that the editor opens. A checkout can also contain
// unsaved-work backups, evidence and approvals, none of which belong here.
import assert from 'node:assert/strict'
import path from 'node:path'
import {zip} from '../core/dev/zip.ts'
import {examples, read, root, sha256, version, write} from './release-editor.ts'

const [output] = process.argv.slice(2)
assert.ok(output && process.argv.length === 3, 'Expected output directory')
const name = 'rox-' + version + '-examples'
const sources = examples(false)
sources.set('cpp-apple-silicon.toml', examples(true).get('cpp/rox.toml')!)
sources.set('README.md', read(path.join(root, 'examples/lessons/README.md')))
for (const file of ['INSTALL.md', 'LICENSE', 'NOTICE']) sources.set(file, read(path.join(root, file)))
const entries = [...sources.keys()].sort().map(file => {
  const text = sources.get(file)!
  assert.ok(text.length && !file.includes('..') && !path.isAbsolute(file))
  return {name: name + '/' + file, data: Buffer.from(text)}
})
const data = zip(entries)
const target = path.join(output, name + '.zip')
write(target, data)
write(target + '.sha256', sha256(data) + '  ' + path.basename(target) + '\n')
console.log(sha256(data), target, entries.length, 'files')
