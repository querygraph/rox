// Only the selected, bundled lesson is staged. The editor and CLI tests
// share the exact same proof, counterexample and replay paths.
import {createHash} from 'node:crypto'
import fs from 'node:fs/promises'
import os from 'node:os'
import path from 'node:path'
import {run} from '../core/process.ts'
import type {Ended} from '../core/process.ts'
import {changed, sourceFiles} from './lessons.ts'
import type {Lesson} from './lessons.ts'

export type Operation = 'prove' | 'witness' | 'replay'
export type Programs = {
  rox: string, vox: string, lox: string, box: string, rat: string, blood: string,
  compiler: string, libclang: string, ftlc: string, antt: string, oxbin: string
}

export function bundled(root: string): Programs {
  const tool = (id: string, name = id) => path.join(root, id, 'tool/bin', name)
  return {
    rox: tool('rox'), vox: tool('vox'), lox: tool('lox'), box: tool('box'), rat: tool('rat'),
    blood: tool('box', 'box-blood'), ftlc: tool('lox', 'ftlc-project'),
    compiler: '/usr/local/opt/llvm/bin/clang++', libclang: '/usr/local/opt/llvm/lib',
    oxbin: path.join(os.homedir(), '.opam/5.4.0+ox/bin'),
    antt: path.join(root, 'vox/tool/vox-antt-linux-amd64.tar.gz')
  }
}

export function engines(p: Programs) {
  const envPath = [p.oxbin, process.env.PATH].join(path.delimiter)
  const quote = (value: string) => JSON.stringify(value)
  return [
    '[rox]', 'program = ' + quote(p.rox),
    '[vox]', 'program = ' + quote(p.vox), '[vox.env]',
    'PATH = ' + quote(envPath), 'VOX_ANTT_IMAGE = ' + quote(p.antt),
    '[box]', 'program = ' + quote(p.box), '[box.env]',
    'BOX_BLOOD = ' + quote(p.blood), 'BOX_ANTT_ARCHIVE = ' + quote(p.antt),
    '[lox]', 'program = ' + quote(p.lox), 'target = "x86_64-linux"', '[lox.env]',
    'FTLC = ' + quote(p.ftlc), 'CLANGXX = ' + quote(p.compiler), 'LIBCLANG_PATH = ' + quote(p.libclang), ''
  ].join('\n')
}

export function hash(s: string) {
  return createHash('sha256').update(s).digest('hex')
}

export type Result = {
  verdict: 'proved' | 'refuted' | 'panic' | 'unknown'
  heading: string, explanation: string, checked: string
  facts: [string, string][], given: string[], statement: string
  operation: Operation | 'reserved'
}

function sameSet(values: unknown, expected: string[]) {
  return Array.isArray(values) && values.length === expected.length && expected.every(s => values.includes(s))
}

function requireAnswer(test: unknown, reason: string): asserts test {
  if (!test) throw Error(reason)
}

export function parse(answer: Ended) {
  try {
    return JSON.parse(answer.out)
  } catch {
    throw Error(answer.err.trim().slice(-1500) || 'The engine did not return a report.')
  }
}

const both = ['antt-new', 'antt-proved']

export function result(l: Lesson, op: Operation, text: string, answer: Ended, example?: Ended): Result {
  const report = parse(answer)
  const edit = op === 'witness'
  const status = edit ? 1 : 0
  requireAnswer(report?.format === 'rox-claims-1' && report.exit === status && answer.status === status,
    report?.message || answer.err.trim() || 'The expected proof result was unavailable. Check Lesson Setup.')
  requireAnswer(report.run?.operation === (edit ? 'check' : op) && report.run.exit === status,
    'This report came from a different operation.')
  const rows = report.evidence?.claims
  requireAnswer(Array.isArray(rows) && rows.length === 1 && rows[0].name === l.claim && rows[0].owner === l.owner
    && rows[0].kind === l.kind && report.sources?.[l.file] === hash(text), 'The answer belongs to another claim or editor version.')
  const row = rows[0]
  requireAnswer(typeof row.statement === 'string' && row.statement.trim() && Array.isArray(row.given) && row.given.every((s: unknown) => typeof s === 'string'),
    'The engine did not identify its statement and assumptions.')
  const context = {statement: row.statement as string, given: row.given as string[], operation: op}
  const rust = l.id === 'rust'
  const checked = rust ? 'Rattle · AnTT' : 'AnTT · new and proved kernels'
  if (!edit) {
    requireAnswer(row.verdict === 'proved' && sameSet(row.checkers, rust ? ['rattle'] : both), 'The proof or checker record is incomplete.')
    return {...context, verdict: 'proved', checked, facts: [],
      heading: op === 'prove' ? 'Proved' : 'Replay passed',
      explanation: op === 'prove' ? 'Rat saved the proof for this version.' : 'Rat checked the original evidence again against the repaired source.'}
  }
  const reason = String(row.why?.[0]?.message || '')
  if (rust) {
    requireAnswer(row.verdict === 'open' && example, 'Expected a Rust safety question and a separate execution.')
    const ran = parse(example)
    const f = ran?.functions?.find((item: {name: string}) => item.name === 'share')
    const witness = f?.example
    requireAnswer(example.status === 1 && ran?.format === 'rox-check-1' && ran.verification?.examples === true
      && ran.verification.fresh === true && ran.verification.cache_hits === 0
      && ran.sources?.[f?.file] === hash(text) && f?.safe === 'yes' && f?.panics === 'may' && witness?.file === f.file
      && /^share\(\d+, 0\)$/.test(witness.call) && /divide by zero/.test(witness.message) && Number.isInteger(witness.line)
      && text.split('\n')[witness.line - 1]?.includes(l.line),
    'Rox did not reproduce a division by zero. An open proof alone is inconclusive.')
    return {...context, verdict: 'panic', heading: 'Panic reproduced', checked: 'Rust execution · proof open',
      explanation: witness.message, facts: [['Call', witness.call], ['Line', String(witness.line)]]}
  }
  requireAnswer(row.verdict === 'refuted' && row.witness, 'A missing proof is not a counterexample.')
  const {inputs, results, checked_by: by} = row.witness
  if (l.id === 'oxcaml') {
    requireAnswer(sameSet(by, ['vox']) && inputs?.subtotal === '5000' && /\b499\b/.test(reason), 'Vox did not supply the boundary order and fee.')
    return {...context, verdict: 'refuted', heading: 'A $50 order pays postage', checked: 'Vox · model execution',
      facts: [['Subtotal', inputs.subtotal], ['Charged', '499'], ['Promised', '0']], explanation: reason}
  }
  requireAnswer(sameSet(by, both) && sameSet(row.checkers, both), 'Both kernels must check this counterexample.')
  if (l.id === 'blood') {
    requireAnswer(inputs?.i === '0' && inputs?.size === '1', 'Box did not return the one-slot counterexample.')
    return {...context, verdict: 'refuted', heading: 'Outside the ring', checked,
      facts: [['Position', inputs.i], ['Size', inputs.size]], explanation: 'With one slot, position 0 must wrap to 0. The edit sends it to 1.'}
  }
  requireAnswer(inputs?.a === '1' && inputs?.b === '0' && results?.pair === '4294967296'
    && results?.specification === '2147483648', 'The packing witness is missing one of the two model results.')
  return {...context, verdict: 'refuted', heading: 'The keys disagree', checked,
    facts: [['Inputs', inputs.a + ', ' + inputs.b], ['Blood', results.pair], ['C++', results.specification]],
    explanation: 'The low word is zero. The high word starts one bit too early in C++.'}
}

export interface Session {
  lesson: Lesson, original: string, dir: string, project: string
}

export async function prepare(l: Lesson, examples: string, parent: string): Promise<Session> {
  await fs.mkdir(parent, {recursive: true})
  const dir = await fs.realpath(await fs.mkdtemp(path.join(parent, l.id + '-')))
  const project = path.join(dir, 'project')
  for (const name of sourceFiles(l)) {
    const to = path.join(project, name)
    await fs.mkdir(path.dirname(to), {recursive: true})
    await fs.copyFile(path.join(examples, l.id, name), to)
  }
  const original = await fs.readFile(path.join(project, l.file), 'utf8')
  changed(l, original)
  return {lesson: l, original, dir, project}
}

export async function check(s: Session, p: Programs, op: Operation, text: string, signal: AbortSignal, progress: (m: string) => void) {
  const {dir, project, lesson: l, original} = s
  const edit = op === 'witness'
  requireAnswer(text === (edit ? changed(l, original) : original), 'This exercise only checks the exact example or its one suggested edit.')
  const overlay = path.join(dir, 'overlay'), file = path.join(overlay, l.file)
  await fs.mkdir(path.dirname(file), {recursive: true})
  await fs.writeFile(file, text)
  const config = path.join(dir, 'engines.toml')
  await fs.writeFile(config, engines(p))
  const env = {...process.env, RAT_ENGINES: config, ROX_RAT: p.rat}
  const call = (args: string[]) => run({command: p.rox, args, cwd: dir, env}, '', signal)
  progress(op === 'replay' ? 'Checking saved evidence' : 'Checking ' + l.claim)
  const args = [edit ? 'check' : op, project, '--out', path.join(dir, edit ? 'edited' : 'proofs'), '--json', '--overlay', overlay]
  const answer = await call(args)
  let example: Ended | undefined
  if (l.id === 'rust' && edit && answer.status === 1) {
    // The only executable example is this exact, bundled, dependency-free file.
    // No workspace source, Cargo manifest, build script or user edit runs here.
    requireAnswer(hash(text) === rustExample, 'Only the shipped Rust example can run.')
    progress('Running the built-in example to look for a panic')
    const isolated = await fs.mkdtemp(path.join(dir, 'explain-'))
    try {
      const sample = path.join(isolated, 'share.rs')
      await fs.writeFile(sample, text, {flag: 'wx'})
      example = await call(['check', '--examples', '--fresh', '--json', sample])
    } finally {
      await fs.rm(isolated, {recursive: true, force: true})
    }
  }
  signal.throwIfAborted()
  return result(l, op, text, answer, example)
}

export const rustExample = '0d5e5602923cc59776ebf9fe923badf94bc28e6bb829fe71965a5252dfccbd26'

export async function reserved(s: Session, p: Programs, signal: AbortSignal): Promise<Result> {
  requireAnswer(s.lesson.id === 'blood', 'This question belongs to the ring lesson.')
  const folder = await fs.mkdtemp(path.join(s.dir, 'reserved-'))
  try {
    const answer = await run({command: p.box, args: ['antt', 'build', path.join(s.project, 'ring'), '--only', 'ring.reserved',
      '--out', path.join(folder, 'evidence'), '--json'], cwd: s.dir,
    env: {...process.env, BOX_BLOOD: p.blood, BOX_ANTT_ARCHIVE: p.antt}}, '', signal)
    const report = parse(answer)
    const row = report?.verdicts?.functions?.find((f: {function: string}) => f.function === 'ring.reserved')
    requireAnswer(answer.status === 2 && report?.format === 'box-antt-1' && row?.verdict === 'unknown'
      && typeof row.why?.[0]?.message === 'string' && row.why[0].message.includes('starts_with'),
      'Box did not return an unknown verdict for reserved.')
    return {operation: 'reserved', verdict: 'unknown', heading: 'No model for reserved', explanation: row.why[0].message,
      checked: 'Box · no proof', facts: [], given: row.given ?? [], statement: 'Does the name start with “ring”?'}
  } finally {
    await fs.rm(folder, {force: true, recursive: true})
  }
}
