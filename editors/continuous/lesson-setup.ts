// Read-only checks for this Intel preview. Never pull images, install tools or run a project.
import fs from 'node:fs/promises'
import path from 'node:path'
import {run} from '../core/process.ts'
import type {Programs} from './lesson-run.ts'
import type {Id} from './lessons.ts'

export async function setup(p: Programs) {
  const issues: Record<Id, string[]> = {rust: [], oxcaml: [], blood: [], cpp: []}
  const all = Object.values(issues)
  const warn = (message: string) => all.forEach(v => v.push(message))
  const available = (file: string, executable = true) =>
    fs.access(file, executable ? fs.constants.X_OK : fs.constants.R_OK).then(() => true, () => false)
  async function probe(command: string, ...args: string[]) {
    try {
      const answer = await run({command, args, env: process.env, cwd: path.dirname(p.rox)}, '', AbortSignal.timeout(10_000))
      return answer.status === 0 ? answer.out.trim() : ''
    } catch { return '' }
  }
  if (process.platform !== 'darwin' || process.arch !== 'x64') warn('Use the Intel Mac preview on an Intel Mac.')
  if (!await available(p.rox) || !await available(p.rat)) warn('Reinstall the preview with its Rox and Rat programs.')
  if (!await available(p.vox) || !await available(path.join(p.oxbin, 'ocamlopt'))) issues.oxcaml.push('Vox needs the 5.4.0+ox compiler switch.')
  if (!await available(p.lox) || !await available(p.ftlc) || !await available(p.compiler) ||
      !await available(path.join(p.libclang, 'libclang.dylib'), false)) issues.cpp.push('Lox needs FTLC and the Intel LLVM tools.')
  const common = (message: string) => [issues.blood, issues.cpp].forEach(v => v.push(message))
  if (!await available(p.box) || !await available(p.blood)) common('Box needs its Blood launcher.')
  if (!await available(p.antt, false)) {
    const missing = 'Reinstall the preview with the AnTT archive.'
    issues.oxcaml.push(missing)
    common(missing)
  }
  // Do not contact a remote daemon even to display the setup page.
  const endpoint = process.env.DOCKER_HOST || await probe('docker', 'context', 'inspect', '--format', '{{.Endpoints.docker.Host}}')
  if (!endpoint.startsWith('unix:///') || !await probe('docker', '--host', endpoint, 'info', '--format', '{{.ServerVersion}}')) {
    warn('Start Docker and choose a local Unix socket.')
  } else {
    const image = (name: string) => probe('docker', '--host', endpoint, 'image', 'inspect', '--format', '{{.Os}} {{.Architecture}}', name)
    if (await image('rox-rattle:b7665f92a83a8442') !== 'linux amd64') issues.rust.push('Prepare the local Rattle image first.')
    const blood = await fs.readFile(p.blood + '.image', 'utf8').then(s => s.trim(), () => '')
    if (!/^sha256:[0-9a-f]{64}$/.test(blood) || await image(blood) !== 'linux amd64') common('Prepare the matching local Blood 0.0.25 image.')
  }
  if (!(await probe('rustc', '--version')).startsWith('rustc ')) issues.rust.push('Rust needs rustc to run the example.')
  return issues
}
