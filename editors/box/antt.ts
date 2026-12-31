// A selected definition has its own report and proof project. Never merge
// its answers with compiler site counts or with a person's review.
import {isDeepStrictEqual as same} from 'node:util'
import fs from 'node:fs/promises'
import path from 'node:path'
import {hash} from './core/text.ts'
import {boxTimeout} from './timeout.ts'
import type {Snapshot, Verdict} from './core/types.ts'
import type {Ended} from './core/process.ts'
import type {FunctionVerdict} from './report.ts'

export const checker = {
  image_layer: 'sha256:3dd03629a8f8903a0cfb1ab12579dc3ad9ed61d02e6adc1a16690d1c9fa6e80f',
  binaries: ['61008ed2c260628a2a73fdce1643d9cdcaeb02d94f9e0acd66c128da80c577f8', '388fc89b22a125f72d275cb5bb737d1a2d8ff206ea02c2fe69ac8119aa8a3be7'],
  kernels: ['new', 'proved']
}
type Claim = {theorem?: string, type?: string, verdict?: string, goal?: string, error?: string, counterexample?: Record<string, string>}
type Portable = {format: string, tool: string, unit: string, functions: FunctionVerdict[]}
type Report = {
  format: string, version: string, selection: string, checker: typeof checker, sources: Record<string, string>, verdicts: Portable,
  blood: {version: string, compiler_sha256: string, head: string, roots: string, bindings: string},
  definitions: Record<string, {project: string, binding: string,
    claims: Claim[] | {path: string, embedded: Claim[], specification: Verdict}}>
}
export type Companion = {spec: string, proof?: string, cpp?: {file: string, symbol: string}}
export type Selection = {id: string, snapshot: Snapshot}
export type Proof = {
  directory: string, row: FunctionVerdict, report: Report, embedded: boolean, inventory: Record<string, string>,
  inputs: Map<string, string>, theorems: string[], companion?: Companion
}

const sha = (s: unknown) => typeof s === 'string' && /^[a-f0-9]{64}$/.test(s)
function requireThat(ok: unknown, why: string): asserts ok {
  if (!ok) throw Error('Incomplete Box evidence. ' + why)
}

// The only C++ translation reviewed with Box. The edited unit is evidence
// of disagreement and must never authorize a positive result.
const original = '348ec6ed18c1a244e7e28488f9479b0315a529dda6ded5ba02b624018425b1b8'
const edit = '15ef899f32e99b1ad2158661d73b4fa354ebabe635fb1952c4abaf979f338c17'
export function packingExample(symbol: string, digest: string, refutation?: boolean) {
  if (symbol !== 'FK::under' || !(digest === original || (digest === edit && refutation !== false))) {
    throw Error('Use the FK::under file from the C++ lesson. Only its shift by 31 can demonstrate the edited example.')
  }
}

export function argumentsFor({snapshot, id}: Selection, folder: string, replay: boolean, extra?: Companion) {
  if (!/^\w+(?:\.\w+)+$/.test(id) || !Object.hasOwn(snapshot.files, snapshot.file)) throw Error('Choose a named Blood function.')
  return [ 'antt', replay ? 'verify' : 'build', snapshot.directory, ...(replay ? [folder] : ['--out', folder]), '--only', id, '--json',
    ...(extra ? ['--spec', extra.spec] : []), ...(extra?.proof ? ['--proof', extra.proof] : []),
    ...(extra?.cpp ? ['--lox', extra.cpp.file, '--cpp-symbol', extra.cpp.symbol] : []) ]
}

function outcome(answers: Verdict[]): Verdict {
  if (answers.includes('refuted')) return 'refuted'
  if (answers.every(a => a === 'unknown')) return 'unknown'
  if (answers.every(a => a === 'proved')) return 'proved'
  return answers.includes('proved') ? 'partial' : 'open'
}

export function parseProof({status, out, err}: Ended, {snapshot, id}: Selection, extra?: Companion) {
  let report: Report
  try { report = JSON.parse(out) }
  catch { throw Error(boxTimeout(err) || err.trim().slice(-1800) || 'Box did not produce an AnTT report.') }
  requireThat(report?.format === 'box-antt-1' && report.version === '0.1.0' && report.selection === 'named Blood definitions' &&
    report.verdicts?.format === 'verdicts-1' && report.verdicts.tool === 'box-antt', 'Expected box-antt-1.')
  const blood = report.blood
  requireThat(/^blood 0\.0\.2[56](?:\s|$)/.test(blood?.version) && [blood.compiler_sha256, blood.head, blood.roots, blood.bindings].every(sha) &&
    same(report.checker, checker), 'Blood or the two kernels differ from the expected versions.')
  const expected = Object.fromEntries(Object.entries(snapshot.files).map(([name, bytes]) => [name, hash(bytes)]))
  requireThat(same(report.sources, expected), 'The saved package differs from the editor. Save all files and verify again.')
  const [row] = report.verdicts.functions
  const def = report.definitions[id]
  requireThat(report.verdicts.functions.length === 1 && row.function === id && row.file === snapshot.file &&
    Number.isInteger(row.line) && row.line >= 1 && row.line <= snapshot.files[row.file].toString().split('\n').length &&
    same(Object.keys(report.definitions), [id]) && def.project === id && sha(def.binding), 'Expected one selected definition.')
  const answers = row.asked.map(q => q.verdict)
  const exit = row.verdict === 'unknown' || answers.includes('unknown') ? 2 : row.verdict === 'proved' ? 0 : 1
  requireThat(status === exit && row.verdict === outcome(answers) && row.asked.every(q => q.text?.trim() && ['proved','open','refuted','unknown'].includes(q.verdict)) &&
    row.given.every(g => typeof g === 'string') && row.why.every(w => typeof w.message === 'string'), 'Contradictory verdict or exit status.')
  const embedded = !Array.isArray(def.claims)
  const claims = Array.isArray(def.claims) ? def.claims : def.claims.embedded
  if (!Array.isArray(def.claims)) {
    requireThat(extra && def.claims.path === 'embedded' && ['unknown', 'open'].includes(def.claims.specification) &&
      answers.at(-1) === def.claims.specification, 'Invalid fallback after the companion failed.')
  }
  requireThat(claims.length + Number(embedded) === answers.length, 'Missing claim.')
  const theorems: string[] = []
  const name = id.split('.').at(-1)
  // With a loop Box doesn't say that the function returns.
  const turns = row.asked[0]?.text.includes(' at any turn of a loop or depth of a call')
  const second = row.asked[1]?.text ?? ''
  const post = turns ? second.startsWith('satisfies ensures ') && second.endsWith(' whenever it returns') : second.startsWith('returns and satisfies ensures ')
  const keys = ['safe', ...(post ? ['post'] : []), ...(extra ? ['exact'] : [])]
  if (answers.length) {
    requireThat(keys.length === answers.length && row.given.length > 0, 'Incomplete list of questions.')
    const safety = `entry is defined and admitted inputs cause no arithmetic or shift trap${turns ? ' at any turn of a loop or depth of a call' : ''}, including in the exit predicate`
    // The second is about code that calls a function with a contract.
    requireThat([safety, safety + ', and meet the contract of each called function'].includes(row.asked[0].text), 'Unexpected safety question.')
    if (extra) requireThat(row.asked.at(-1)?.text.startsWith('result agrees with Spec.' + name + ' (AnTT SHA-256 '), 'Unexpected specification question.')
  }
  for (const [i, claim] of claims.entries()) {
    const answer = answers[i], key = keys[i] + '_' + name
    if (answer === 'open') {
      requireThat(claim.goal === key && claim.error && !claim.theorem, 'Missing open goal.')
      continue
    }
    const goal = (answer === 'refuted' ? 'counter_' : '') + key
    requireThat(['proved','refuted'].includes(answer) && claim.verdict === answer && claim.theorem === 'boxproof.checked_' + goal &&
      claim.type === 'boxproof.Goals.Goal_' + goal, 'Missing theorem or counterexample.')
    theorems.push(goal)
  }
  return {report, row, embedded, theorems}
}

export function checkLog(log: string, goals: string[]) {
  // Match the pinned antt-core output read by box-antt/src/tools.rs.
  requireThat(log.endsWith('\npassed\n'), 'Kernel replay did not pass.')
  const lines = log.slice(0, -'\npassed\n'.length).split('\n')
  const summary = /^"cache": ([1-9][0-9]*) modules checked; (?:left for last: [1-9][0-9]* large proofs?; )?not checked: 0 files with statements alone, 0 second files with the same items(?:; not read: 1 other file, the folder "cache\/records")?$/
  let modules: string | undefined
  let i = 0
  for (const kernel of checker.kernels) {
    requireThat(lines[i++] === 'kernel: ' + kernel, 'Missing kernel ' + kernel)
    const count = summary.exec(lines[i++])?.[1]
    requireThat(count && (!modules || count === modules), 'Incomplete check by ' + kernel)
    modules = count
  }
  requireThat(/^checked: [1-9][0-9]* items$/.test(lines[i++]) &&
    lines[i++] === 'native extensions enabled: none; items that took an answer from native code: 0', 'Incomplete kernel log.')
  const pending = new Set(goals.map(goal => '"boxproof.checked_' + goal + '" : "boxproof.Goals.Goal_' + goal + '"'))
  requireThat(pending.size > 0 && pending.size === goals.length, 'Empty or duplicate theorem request.')
  const trust = /^-- it rests on [0-9]+ other items?; items that took an answer from native code: 0; axioms: none$/
  const reserved = /^\s*(?:kernel:|checked:|"cache":|"boxproof\.checked_|-- it rests on|===== Box kernel replay|passed|failed)|not checked:|native extensions enabled:|from native code:|axioms:/
  while (i < lines.length) {
    const line = lines[i++]
    if (line.startsWith('"boxproof.checked_')) {
      requireThat(pending.delete(line) && trust.test(lines[i++]), 'Unconfirmed or unexpected theorem.')
    } else requireThat(!reserved.test(line), 'Unexpected kernel report line.')
  }
  requireThat(pending.size === 0, 'Missing theorem.')
}

// Only read fixed names derived from the selected function. The inventory
// is used for comparison, never as a list of paths to open.
export async function artifact(proof: Proof, relative: string) {
  const name = proof.row.function + '/' + relative
  const bytes = await fs.readFile(path.join(proof.directory, name))
  requireThat(hash(bytes) === proof.inventory[name], 'Changed ' + relative)
  return bytes.toString()
}

export async function evidence(ended: Ended, selected: Selection, directory: string, companion?: Companion): Promise<Proof> {
  const parsed = parseProof(ended, selected, companion)
  const {report, theorems, embedded} = parsed
  const inventory = JSON.parse(await fs.readFile(path.join(directory, 'files.json'), 'utf8'))
  for (const [file, expected] of [['report.json', report], ['verdicts.json', report.verdicts]] as const) {
    const bytes = await fs.readFile(path.join(directory, file))
    requireThat(hash(bytes) === inventory[file] && same(JSON.parse(bytes.toString()), expected), 'Changed ' + file)
  }
  const inputs = new Map<string, string>()
  const proof: Proof = {...parsed, directory, companion, inventory, inputs}
  const read = (name: string) => artifact(proof, name)
  const def = JSON.parse(await read('definition.json'))
  requireThat(def.file === selected.snapshot.file && def.name === selected.id && def.hash === report.definitions[selected.id].binding, 'Wrong binding.')
  if (theorems.length) {
    const prefix = embedded ? 'embedded/' : ''
    const log = await read(prefix + 'kernels.log')
    checkLog(log, theorems)
    for (const file of ['Word', 'Code', 'Goals', 'Lib']) await read(prefix + 'src/' + file + '.antt')
  }
  if (companion && parsed.row.asked.length) {
    const spec = hash(await read('src/Spec.antt'))
    inputs.set(companion.spec, spec)
    let extra = ''
    // A checked difference needs no proof. Box keeps the authored one outside the project that the kernels read.
    const differs = parsed.row.asked.at(-1)?.verdict === 'refuted'
    if (companion.proof) inputs.set(companion.proof, hash(await read(differs ? 'unused/Proof.antt' : 'src/Proof.antt')))
    if (companion.cpp) {
      const lox = JSON.parse(await read('lox.json'))
      const [unit] = lox.units
      requireThat(lox.format === 'lox-check-1' && lox.status === 'model' && lox.units.length === 1 &&
        same(unit.selected, [companion.cpp.symbol]) && unit.ftlc_unit.source_sha256 === lox.source_sha256 &&
        sha(lox.source_sha256) && sha(lox.lox_sha256) && sha(lox.compiler_sha256), 'Unexpected Lox model.')
      packingExample(companion.cpp.symbol, lox.source_sha256, differs)
      requireThat(same(unit.ftlc_unit.headers, {}), 'The reviewed C++ example has no headers.')
      inputs.set(companion.cpp.file, lox.source_sha256)
      const original = await read('lox/Code.antt')
      requireThat(original.startsWith('from lox.Word use ') &&
        original.replace('from lox.Word use ', 'from boxproof.CppWord use ') === await read('src/Cpp.antt'), 'Different C++ model.')
      const words = await read('src/CppWord.antt')
      const symbol = companion.cpp.symbol
      extra = ', Lox ' + symbol + ' SHA-256 ' + hash([symbol, hash(words), hash(original)].join(':'))
    }
    const name = selected.id.split('.').at(-1)
    requireThat(parsed.row.asked.at(-1)?.text === 'result agrees with Spec.' + name + ' (AnTT SHA-256 ' + spec + extra + ')',
      'The question refers to a different specification or Lox extraction.')
  }
  return proof
}

export function summary({row, report, theorems, embedded}: Proof) {
  return ['Box AnTT · ' + row.function + ' · ' + row.verdict, row.file + ' · line ' + row.line, '',
    ...row.given, '', ...row.asked.map(q => q.verdict + ' · ' + q.text),
    ...row.why.map(w => boxTimeout(w.message) ?? (w.cause + ' · ' + w.message)),
    '', ...(embedded ? ['The companion did not pass. Embedded claims were checked separately.'] : []),
    ...(theorems.length ? ['Both AnTT kernels checked ' + theorems.length + ' theorem(s) without axioms.', ...theorems.map(key => 'boxproof.checked_' + key)] : []),
    report.blood.version, 'Only the questions above concern this source model. Compiler site checks and human approval are separate.'].join('\n')
}
