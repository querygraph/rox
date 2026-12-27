// Test the editor and make a VSIX in _build/, for this machine or for those that the command line names.
// Each needs `rustup target add` for its target. `--manifest` only writes package.json again.
import {execFileSync} from 'node:child_process'
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import {build, writeManifest} from '../core/dev/build.ts'

const here = import.meta.dirname, root = path.join(here, '../..'), rox = path.join(root, 'rox')
const TARGETS: Record<string, string> = {'darwin-x64': 'x86_64-apple-darwin', 'darwin-arm64': 'aarch64-apple-darwin', 'linux-x64': 'x86_64-unknown-linux-musl'}

function program(platform: string) {
  const target = TARGETS[platform]
  if (!target) throw Error('Rox has no build for ' + platform + '.')
  // A program names the files that it was built from. Those of this machine are nobody's business.
  const flags = [[os.homedir(), '/home'], [fs.realpathSync(rox), '/rox']].map(([from, to]) => `--remap-path-prefix=${from}=${to}`)
  const env = {...process.env, CARGO_ENCODED_RUSTFLAGS: [...flags, '-Cstrip=symbols'].join('\x1f'), CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER: 'rust-lld'}
  execFileSync('cargo', ['build', '--release', '--locked', '--quiet', '--bin', 'rox', '--target', target], {cwd: rox, stdio: 'inherit', env})
  const made = path.join(process.env.CARGO_TARGET_DIR || path.join(rox, 'target'), target, 'release/rox')
  if (fs.readFileSync(made).includes(os.homedir())) throw Error('The program for ' + platform + ' names the home folder.')
  return made
}

if (process.argv.includes('--manifest')) {
  writeManifest(here)
} else {
  const wanted = process.argv.slice(2), own = `${process.platform}-${process.arch}`
  for (const platform of wanted.length ? wanted : [own]) {
    const made = program(platform)
    // The tests run the program that goes into the extension, if it is one for this machine.
    if (platform === own) process.env.ROX_PROGRAM = made
    else delete process.env.ROX_PROGRAM
    console.log(build({
      folder: here, types: path.join(here, '..'), files: {'LICENSE.txt': path.join(root, 'LICENSE'), 'NOTICE.txt': path.join(root, 'NOTICE'), 'example/tank.rs': path.join(here, 'example/tank.rs'), 'tool/bin/rox': made},
      programs: ['tool/bin/rox'], platform, out: path.join(root, '_build'),
    }))
  }
}
