'use strict'

// The smallest whole adapter. A line `name = body ; rule` is a function, and it is proved unless its body is `no`.
// The rule can't be read if the body is `no`, or if it is `lost`.
// The check says nothing about one whose body is `skip`.
import fs from 'node:fs'
import path from 'node:path'
import type {ExtensionContext} from 'vscode'
import {hash} from '../../text.ts'
import type {Adapter, Found, FunctionList} from '../../types.ts'

interface Line {name: string, body: string, rule?: string, line: number}
interface Outline extends FunctionList {project?: string}
interface Judged extends Found {rule?: string | null}

/** For the tests. */
export const seen: {outlines: number, disposed: number, context?: ExtensionContext} = {outlines: 0, disposed: 0}
const lines = (text: string): Line[] => text.split('\n').flatMap((line, i) => {
  const match = /^(\w+) = (\w+)(?: ; (.+))?$/.exec(line)
  return match ? [{name: match[1], body: match[2], rule: match[3], line: i + 1}] : []
})
const project = (folder: string) => fs.existsSync(path.join(folder, 'toy.project')) ? hash(fs.readFileSync(path.join(folder, 'toy.project'))) : undefined

export const adapter: Adapter<Outline, Line[], Judged> = {
  id: 'toy', name: 'Toy', extension: '.toy',
  outline({file, text}) {
    seen.outlines++
    let at = 0
    const starts = text.split('\n').map(line => { const start = at; at += Buffer.byteLength(line) + 1; return start })
    return {proof: false, source: hash(text), project: project(path.dirname(file)), functions: lines(text).map(f => {
      const start = starts[f.line - 1]
      return {name: f.name, bytes: [start, start + f.name.length + 3 + f.body.length], nameBytes: [start, start + f.name.length]}
    })}
  },
  capture: ({file}) => ({directory: path.dirname(file), file: path.basename(file), names: [path.basename(file)], optional: ['toy.project']}),
  affectsOutline: file => path.basename(file) === 'toy.project',
  agrees: (snapshot, outline) => (snapshot.files['toy.project'] && hash(snapshot.files['toy.project'])) === outline.project,
  check: async ({snapshot}) => lines(snapshot.files[snapshot.file].toString()),
  read: (found, {file}) => ({problems: [], rows: [], functions: Object.fromEntries(found.filter(f => f.body !== 'skip').map(f => [f.name,
    {verdict: f.body === 'no' ? 'open' : 'proved', sentence: f.body, place: {file, line: f.line}, rule: ['no', 'lost'].includes(f.body) ? null : f.rule, facts: {line: f.line}}]))}),
  rule(result, id) {
    const rule = result.functions[id]?.rule
    return rule ? {digest: hash(rule), title: rule, rows: [], contract: {rule}} : rule === null ? null : undefined
  },
  commands({context, register, reset}) {
    seen.context = context
    register('drop', () => reset('Dropped'))
  },
  async setup({options, progress}) {
    progress('Looking')
    if (options.loud) throw Error('Too loud.')
    return [{label: 'All there', icon: 'pass'}]
  },
  example: 'example.toy',
  dispose() { seen.disposed++ }
}
