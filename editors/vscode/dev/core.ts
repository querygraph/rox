// Copy the editor core that Rox shares with Vox, and record what was copied. The core lives in
// the grotto repository, so change it there by pull request. The tests compare the copy with core.json.
//   node editors/vscode/dev/core.ts GROTTO_CHECKOUT
import {execFileSync} from 'node:child_process'
import fs from 'node:fs'
import path from 'node:path'
import {hash} from '../../core/text.ts'

const editors = path.join(import.meta.dirname, '../..')

/** The digest of each file in a copy of the core. */
export const digests = (folder: string): Record<string, string> => Object.fromEntries(
  fs.readdirSync(folder, {recursive: true, withFileTypes: true})
    .filter(entry => entry.isFile()).map(entry => path.join(entry.parentPath, entry.name)).sort()
    .map(place => [path.relative(folder, place), hash(fs.readFileSync(place))]))

function copy(grotto: string) {
  const source = path.join(grotto, 'editors/core'), target = path.join(editors, 'core')
  const git = (...args: string[]) => execFileSync('git', ['-C', source, ...args], {encoding: 'utf8'}).trim()
  if (git('status', '--porcelain', '--', '.')) throw Error('Commit the core in grotto first.')
  const names = git('ls-files', '.').split('\n')
  fs.rmSync(target, {recursive: true, force: true})
  for (const name of names) {
    fs.mkdirSync(path.dirname(path.join(target, name)), {recursive: true})
    fs.copyFileSync(path.join(source, name), path.join(target, name))
  }
  const revision = git('log', '-1', '--format=%H', '--', '.')
  fs.writeFileSync(path.join(editors, 'core.json'), JSON.stringify({revision, files: digests(target)}, null, 2) + '\n')
  return `Copied ${names.length} files from ${revision}`
}

if (import.meta.main) {
  if (!process.argv[2]) throw Error('Name a checkout of grotto.')
  console.log(copy(process.argv[2]))
}
