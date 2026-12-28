// Test Box's part of the editor and make a VSIX with Box alone in _build/, for this machine or for those that the command
// line names. Each needs `rustup target add` for its target. `--manifest` only writes package.json again.
// The one extension that people install has Box beside Rox and Vox. This one is for trying Box by itself.
import {execFileSync} from 'node:child_process'
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import {build, writeManifest} from '../core/dev/build.ts'

const here = import.meta.dirname, root = path.join(here, '../..'), box = path.join(root, 'box')
const example = Object.fromEntries(['words/package.blood', 'words/words.blood', 'bridge/Spec.antt', 'bridge/Proof.antt', 'bridge/under.cpp']
  .map(name => ['example/' + name, path.join(root, 'box-antt/examples', name)]))
const TARGETS: Record<string, string> = {'darwin-x64': 'x86_64-apple-darwin', 'darwin-arm64': 'aarch64-apple-darwin', 'linux-x64': 'x86_64-unknown-linux-musl'}

function program(platform: string) {
  const target = TARGETS[platform]
  if (!target) throw Error('Box has no build for ' + platform + '.')
  // A program names the files that it was built from. Those of this machine are nobody's business.
  const flags = [[os.homedir(), '/home'], [fs.realpathSync(box), '/box']].map(([from, to]) => `--remap-path-prefix=${from}=${to}`)
  const env = {...process.env, CARGO_ENCODED_RUSTFLAGS: [...flags, '-Cstrip=symbols'].join('\x1f'), CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER: 'rust-lld'}
  execFileSync('cargo', ['build', '--release', '--locked', '--quiet', '--bin', 'box', '--target', target], {cwd: box, stdio: 'inherit', env})
  const made = path.join(process.env.CARGO_TARGET_DIR || path.join(box, 'target'), target, 'release/box')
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
    if (platform === own) process.env.BOX_PROGRAM = made
    else delete process.env.BOX_PROGRAM
    console.log(build({
      folder: here, types: path.join(here, '..'), files: {...example, 'LICENSE.txt': path.join(root, 'LICENSE'), 'NOTICE.txt': path.join(root, 'NOTICE'), 'tool/bin/box': made},
      programs: ['tool/bin/box'], platform, out: path.join(root, '_build'),
    }))
  }
}
