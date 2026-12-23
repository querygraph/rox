// The TypeScript compiler that is installed for the editors.
import {execFileSync} from 'node:child_process'
import fs from 'node:fs'
import {createRequire} from 'node:module'
import path from 'node:path'

function tsc(...args: string[]) {
  let found: string
  try {
    found = createRequire(import.meta.url).resolve('typescript/package.json')
  } catch {
    throw Error('Run `npm ci` first, in the folder above that has package-lock.json.')
  }
  execFileSync(process.execPath, [path.join(path.dirname(found), 'bin/tsc'), ...args], {stdio: 'inherit'})
}

/** Check the types of a whole project, which writes nothing. */
export const checkTypes = (project: string) => tsc('--noEmit', '-p', project)

/** Compile a project into a folder. */
export function compile(project: string, out: string) {
  fs.mkdirSync(out, {recursive: true})
  tsc('-p', project, '--outDir', out)
}
