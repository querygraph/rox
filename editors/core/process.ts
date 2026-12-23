import {spawn} from 'node:child_process'
import type {ChildProcess} from 'node:child_process'
import type {Failure} from './types.ts'

export interface Tool {command: string, args: string[], env: NodeJS.ProcessEnv, cwd: string}
export interface Ended {status: number | null, out: string, err: string}

// Stop a tool and everything that it started.
export function cancel(child: ChildProcess) {
  if (child.exitCode !== null || !child.pid) return
  try {
    if (process.platform === 'win32') child.kill()
    else process.kill(-child.pid, 'SIGTERM')
  } catch (error) {
    if ((error as Failure).code !== 'ESRCH') throw error
  }
}

// Start a tool without a shell, in a group of its own that cancel() can stop.
export function launch(tool: Tool) {
  return spawn(tool.command, tool.args, {cwd: tool.cwd, env: tool.env, shell: false,
    detached: process.platform !== 'win32', stdio: ['pipe', 'pipe', 'pipe']})
}

// Run a tool to its end. `line` sees each line of standard error.
export function run(tool: Tool, input: string, signal: AbortSignal, line?: (line: string) => void) {
  signal.throwIfAborted()
  return new Promise<Ended>((resolve, reject) => {
    const child = launch(tool)
    const stop = () => cancel(child)
    signal.addEventListener('abort', stop, {once: true})
    const out: Buffer[] = [], err: Buffer[] = []
    let failed: Error | undefined, rest = ''
    child.stdout.on('data', data => out.push(data))
    child.stderr.on('data', data => {
      err.push(data)
      const lines = (rest + data).split('\n')
      rest = lines.pop()!
      if (line) lines.forEach(each => line(each))
    })
    child.on('error', error => { failed = error })
    child.stdin.on('error', (error: Failure) => { if (error.code !== 'EPIPE') failed = error })
    child.once('close', status => {
      signal.removeEventListener('abort', stop)
      if (signal.aborted) return reject(signal.reason)
      if (failed) return reject(failed)
      resolve({status, out: Buffer.concat(out).toString(), err: Buffer.concat(err).toString()})
    })
    child.stdin.end(input)
  })
}

