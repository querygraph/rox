// Test the editor and make a VSIX in _build/, for this machine. `--manifest` only writes package.json again.
import {execFileSync} from 'node:child_process'
import path from 'node:path'
import {build, writeManifest} from '../core/dev/build.ts'

const here = import.meta.dirname, root = path.join(here, '../..')
if (process.argv.includes('--manifest')) {
  writeManifest(here)
} else {
  execFileSync('cargo', ['build', '--release', '--quiet'], {cwd: path.join(root, 'rox'), stdio: 'inherit'})
  console.log(build({
    folder: here, types: path.join(here, '..'), files: {'LICENSE.txt': path.join(root, 'LICENSE'), 'NOTICE.txt': path.join(root, 'NOTICE'), 'tool/bin/rox': path.join(root, 'rox/target/release/rox')}, programs: ['tool/bin/rox'],
    platform: `${process.platform}-${process.arch}`, out: path.join(root, '_build'),
  }))
}
