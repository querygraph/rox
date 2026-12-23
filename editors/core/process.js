'use strict'

const {spawn} = require('node:child_process')

// Stop a tool and everything that it started.
function cancel(child) {
  if (child.exitCode !== null || !child.pid) return
  try {
    if (process.platform === 'win32') child.kill()
    else process.kill(-child.pid, 'SIGTERM')
  } catch (error) {
    if (error.code !== 'ESRCH') throw error
  }
}

// Start {command, args, env, cwd} without a shell, in a group of its own that cancel() can stop.
function launch(tool) {
  return spawn(tool.command, tool.args, {cwd: tool.cwd, env: tool.env, shell: false,
    detached: process.platform !== 'win32', stdio: ['pipe', 'pipe', 'pipe']})
}

// Run a tool to its end. Gives {status, out, err}. `line` sees each line of standard error.
function run(tool, input, signal, line) {
  signal.throwIfAborted()
  return new Promise((resolve, reject) => {
    const child = launch(tool)
    const stop = () => cancel(child)
    signal.addEventListener('abort', stop, {once: true})
    const out = [], err = []
    let failed, rest = ''
    child.stdout.on('data', data => out.push(data))
    child.stderr.on('data', data => {
      err.push(data)
      const lines = (rest + data).split('\n')
      rest = lines.pop()
      if (line) lines.forEach(line)
    })
    child.on('error', error => { failed = error })
    child.stdin.on('error', error => { if (error.code !== 'EPIPE') failed = error })
    child.once('close', status => {
      signal.removeEventListener('abort', stop)
      if (signal.aborted) return reject(signal.reason)
      if (failed) return reject(failed)
      resolve({status, out: Buffer.concat(out).toString(), err: Buffer.concat(err).toString()})
    })
    child.stdin.end(input)
  })
}

module.exports = {launch, run, cancel}
