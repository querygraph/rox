// A setup check must not pull an image, install a tool or run a project.
import fs from 'node:fs/promises'
import path from 'node:path'
import {run} from '../core/process.ts'
import type {Ended} from '../core/process.ts'
import {bloodVersion} from '../box/blood.ts'
import {ids, lessons} from './lessons.ts'
import type {Programs} from './lesson-run.ts'
import type {Id} from './lessons.ts'

export const sections = {
  extension: 'Install Rox in VS Code', docker: 'Set up Docker', rust: 'Rust and Rattle',
  oxcaml: 'OxCaml and Vox', blood: 'Blood and Box', cpp: 'C++ and Lox'
} as const
export type Section = keyof typeof sections
export type Issue = {section: Section, message: string}

export function lessonPicker(issues: Record<Id, Issue[]>) {
  const ready = ids.every(id => !issues[id].length)
  return {
    choices: ids.map(id => ({
      id, label: lessons[id].language,
      description: issues[id].length ? 'Setup needed' : 'Local tools found',
      detail: issues[id].map(issue => issue.message).join(' ') || lessons[id].title
    })),
    placeHolder: ready ? 'Choose a lesson to open its walkthrough' : 'Choose a language for setup instructions or its walkthrough'
  }
}

export function bloodInstallCommand(file: string) {
  if (!path.isAbsolute(file) || /[\r\n]/.test(file)) throw Error('Open the Blood instructions to locate linux-blood.sh.')
  return "bash '" + file.replaceAll("'", "'\\''") + "' prepare \"$HOME/Downloads/blood-" + bloodVersion + "-linux-x86_64.tar.gz\""
}

export interface LocalTools {
  system: string
  socket?: string
  available(file: string, executable?: boolean): Promise<boolean>
  probe(command: string, ...args: string[]): Promise<string>
  syntax(command: string, args: string[], source: string): Promise<Ended>
}

function local(p: Programs): LocalTools {
  return {
    system: process.platform + '-' + process.arch,
    socket: process.env.DOCKER_CONTEXT ? undefined : process.env.DOCKER_HOST,
    available: async (file, executable = true) => {
      try {
        await fs.access(file, executable ? fs.constants.X_OK : fs.constants.R_OK)
        return (await fs.stat(file)).isFile()
      } catch { return false }
    },
    async probe(command, ...args) {
      try {
        const env = {...process.env, RUSTUP_AUTO_INSTALL: '0'}
        const answer = await run({command, args, env, cwd: path.dirname(p.rox)}, '', AbortSignal.timeout(15_000))
        return answer.status === 0 ? answer.out.trim() : ''
      } catch { return '' }
    },
    syntax(command, args, source) {
      return run({command, args, env: process.env, cwd: path.dirname(p.rox)}, source, AbortSignal.timeout(15_000))
    }
  }
}

// The panic example is a standalone file. Rox builds it with rustc --test --edition 2024.
export async function rustProblem(p: Programs, tools = local(p)) {
  const version = await tools.probe('rustc', '--version')
  if (!version) return 'Install rustc 1.85 or newer to run the failing example.'
  const match = /^rustc (\d+)\.(\d+)\.\d+(?:-[\w.-]+)?(?:\s|$)/.exec(version)
  if (!match) return 'Could not read the rustc version. Install Rust 1.85 or newer.'
  const major = Number(match[1]), minor = Number(match[2])
  if (major < 1 || (major === 1 && minor < 85)) {
    return `Rust ${major}.${minor} is too old for this lesson. Install 1.85 or newer.`
  }
}

// The driver can report a version even when stale headers hide the SDK's
// C++ library. Check a fixed, local input before choosing a toolchain.
// Both setup and the proof path call this, including direct walkthroughs.
type Clang = Pick<Programs, 'compiler' | 'libclang'>
export async function selectClang(p: Programs, tools = local(p)): Promise<Clang | {problem: string}> {
  const mac = tools.system.startsWith('darwin-')
  const lib = mac ? 'libclang.dylib' : 'libclang.so'
  async function* candidates(): AsyncGenerator<Clang> {
    yield {compiler: p.compiler, libclang: p.libclang}
    if (!mac || !p.automaticClang) return
    const developer = await tools.probe('/usr/bin/xcode-select', '-p')
    if (path.isAbsolute(developer)) {
      const usr = path.join(developer, 'Toolchains/XcodeDefault.xctoolchain/usr')
      yield {compiler: path.join(usr, 'bin/clang++'), libclang: path.join(usr, 'lib')}
    }
    const llvm = (tools.system === 'darwin-x64' ? '/usr/local' : '/opt/homebrew') + '/opt/llvm'
    yield {compiler: llvm + '/bin/clang++', libclang: llvm + '/lib'}
  }
  let sdk: string | undefined, diagnostic: string | undefined
  let missing = 'Install clang++ for the C++ reader or set lox.clang to its absolute path.'
  for await (const pair of candidates()) {
    const {compiler, libclang} = pair
    if (!compiler || !await tools.available(compiler) || !/clang version /i.test(await tools.probe(compiler, '--version'))) continue
    if (!libclang || !(await tools.available(libclang, false) || await tools.available(path.join(libclang, lib), false))) {
      missing = 'Install the matching ' + lib + ' or set lox.libclang to its absolute path.'
      continue
    }
    const args = ['-std=c++23', '-fsyntax-only', '-x', 'c++', '-']
    if (mac) {
      sdk ??= await tools.probe('/usr/bin/xcrun', '--show-sdk-path')
      if (!path.isAbsolute(sdk)) return {problem: 'xcrun could not find the macOS SDK. Check your active developer tools.'}
      args.unshift('-isysroot', sdk)
    }
    try {
      const answer = await tools.syntax(compiler, args, '#include <array>\n')
      if (answer.status === 0) return pair
      const line = answer.err.split('\n').find(s => /error:/i.test(s)) || answer.err.trim().split('\n')[0]
      diagnostic ??= line?.trim().slice(0, 300) || 'The C++23 header check failed.'
    } catch (e) {
      diagnostic ??= e instanceof Error ? e.message : 'The C++23 header check could not run.'
    }
  }
  if (!diagnostic) return {problem: missing}
  return {problem: diagnostic + ' Check the C++ installation or set lox.clang and lox.libclang to a matching pair.'}
}

export async function setup(p: Programs, tools = local(p)) {
  const issues: Record<Id, Issue[]> = {rust: [], oxcaml: [], blood: [], cpp: []}
  const add = (targets: readonly Id[], section: Section, message: string) => {
    for (const id of targets) issues[id].push({section, message})
  }
  const common = (message: string) => add(ids, 'extension', message)
  const included = async (file: string, title: string, targets: readonly Id[], executable = true) => {
    const present = await tools.available(file, executable)
    if (!present) add(targets, 'extension', 'Reinstall Rox to restore ' + title + '.')
    return present
  }
  if (!['darwin-x64', 'darwin-arm64', 'linux-x64'].includes(tools.system)) {
    common('Choose a Rox package for your computer and VS Code architecture.')
    return issues
  }
  const intel = tools.system === 'darwin-x64'
  await included(p.rox, 'the Rox command', ids)
  // A standalone build can report the same version without implementing
  // the project interface. Ask for the subcommand's help, never a proof.
  if (await included(p.rat, 'Rat', ids)) {
    const help = await tools.probe(p.rat, 'claims', '--help')
    if (!/\brat claims\b/.test(help)) common('The bundled Rat cannot run rat claims. Reinstall Rox.')
  }
  if (await included(p.vox, 'Vox', ['oxcaml'])) {
    const help = await tools.probe(p.vox, 'claims', '--help=plain')
    if (!/\bvox claims\b/.test(help)) add(['oxcaml'], 'extension', 'The bundled Vox cannot run vox claims. Reinstall Rox.')
  }
  await included(p.box, 'Box', ['blood', 'cpp'])
  await included(p.lox, 'Lox', ['cpp'])
  await included(p.ftlc, intel ? 'the FTLC launcher' : 'FTLC 0.4.24', ['cpp'])
  if (intel) {
    await included(p.installer, 'linux-blood.sh', ['blood', 'cpp'], false)
    await included(path.join(path.dirname(p.ftlc), 'ftlc'), 'the FTLC script', ['cpp'])
    await included(path.join(path.dirname(p.ftlc), 'ftlc-x64-linux'), 'FTLC 0.4.24', ['cpp'])
  }
  await included(p.antt, 'the AnTT archive', ['oxcaml', 'blood', 'cpp'], false)

  const missing = !p.blood || (path.isAbsolute(p.blood) && !await tools.available(p.blood))
  const fix = intel ? 'Run Rox: Show Blood Install Command or check box.blood.' : 'Install Blood ' + bloodVersion + ' or set box.blood.'
  if (missing) add(['blood', 'cpp'], 'blood', p.blood ? 'No executable at ' + p.blood + '. ' + fix : 'Choose an absolute path for box.blood.')

  // Inspect the local context before doing anything that talks to a daemon.
  const endpoint = tools.socket || await tools.probe('docker', 'context', 'inspect', '--format', '{{.Endpoints.docker.Host}}')
  if (!endpoint.startsWith('unix:///')) {
    add(ids, 'docker', endpoint ? 'Select a local Docker context with a Unix socket.' : 'Install the Docker CLI and choose a local context.')
  } else if (!await tools.probe('docker', '--host', endpoint, 'info', '--format', '{{.ServerVersion}}')) {
    add(ids, 'docker', 'Start the local Docker engine and check docker info.')
  } else {
    const image = (name: string) => tools.probe('docker', '--host', endpoint, 'image', 'inspect', '--format', '{{.Os}} {{.Architecture}}', name)
    if (await image('rox-rattle:b7665f92a83a8442') !== 'linux amd64') add(['rust'], 'rust', 'Run Rox → Check Setup to prepare Rattle for Linux x86-64.')
    // The Intel launcher runs a local container, with --pull=never.
    // Only ask for a version after checking the user's Docker endpoint.
    if (!missing) {
      const version = await tools.probe(p.blood, '--version')
      if (!version.startsWith('blood ' + bloodVersion + ' ')) {
        const found = version ? 'Found ' + version.split('\n')[0].slice(0, 120) + '.' : 'Blood did not report a version.'
        add(['blood', 'cpp'], 'blood', found + ' The lesson needs Blood ' + bloodVersion + '. ' + fix)
      }
    }
  }
  const rust = await rustProblem(p, tools)
  if (rust) add(['rust'], 'rust', rust)
  const compiler = path.join(p.oxbin, 'ocamlopt')
  if (!await tools.available(compiler) || await tools.probe(compiler, '-version') !== '5.4.0+ox') {
    add(['oxcaml'], 'oxcaml', 'Install the 5.4.0+ox switch in the default opam folder.')
  }
  const clang = await selectClang(p, tools)
  if ('problem' in clang) add(['cpp'], 'cpp', clang.problem)
  return issues
}
