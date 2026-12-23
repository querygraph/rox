'use strict'

// Test the editor and make a VSIX in _build/, for this machine. `--manifest` only writes package.json again.
const {execFileSync} = require('node:child_process')
const path = require('node:path')
const {build, writeManifest} = require('../core/dev/build')

const root = path.join(__dirname, '../..')
if (process.argv.includes('--manifest')) {
  writeManifest(__dirname)
} else {
  execFileSync('cargo', ['build', '--release', '--quiet'], {cwd: path.join(root, 'rox'), stdio: 'inherit'})
  console.log(build({
    folder: __dirname, files: {'LICENSE.txt': path.join(root, 'LICENSE'), 'NOTICE.txt': path.join(root, 'NOTICE'), 'tool/bin/rox': path.join(root, 'rox/target/release/rox')}, programs: ['tool/bin/rox'],
    platform: `${process.platform}-${process.arch}`, out: path.join(root, '_build'),
  }))
}
