import {continuous, reports} from './continuous.ts'
// What the shared editor needs to know about Rust and Rox.
import os from 'node:os'
import path from 'node:path'
import * as process_ from './core/process.ts'
import {hash} from './core/text.ts'
import type {Adapter, Options, Place, Problem, Question, Result, Row, Rule, Snapshot, Verdict} from './core/types.ts'
import type {FunctionVerdict, Judged, Outline, Report, RuleVerdict} from './report.ts'

function tool(options: Options, args: string[]): process_.Tool {
  const bundled = path.join(options.extension, 'tool', 'bin', 'rox')
  const command = options.executable || bundled
  if (!path.isAbsolute(command)) throw Error('Choose an absolute path for rox.executable.')
  // An editor started from the Dock doesn't have the shell's search path.
  const folders = [...(process.env.PATH || '').split(path.delimiter), path.join(os.homedir(), '.cargo/bin'), path.join(os.homedir(), '.local/bin'), '/opt/homebrew/bin', '/usr/local/bin', '/usr/bin', '/bin']
  const env = {...process.env, PATH: [...new Set(folders.filter(p => path.isAbsolute(p)))].join(path.delimiter)}
  return {command, args, env, cwd: options.cwd}
}

function parsed({out, err, status}: process_.Ended) {
  try {
    if (status === 0 || status === 1) return JSON.parse(out)
  } catch {
    // Use the tool's explanation below.
  }
  throw Error(err.split('\n').filter(line => line && !line.startsWith('{')).join('\n').slice(-1600).trim() || 'Rox stopped without a report.')
}

// An outline is kept for as long as its own file stays as it is. Another file of the crate can gain or lose a module
// meanwhile, and then the list of the crate's files that came with the outline is old. Rox says so before it proves
// anything, `read` notes it here with the text that the editor showed, and the next snapshot asks for the list again.
interface Asked {file: string, text: string, options: Options}
const asked = new WeakMap<Outline, Asked>(), renewed = new WeakMap<Outline, Outline>()
const old = new Map<string, Record<string, string>>()
const shown = (snapshot: Pick<Snapshot, 'directory' | 'files'>) =>
  Object.fromEntries(Object.entries(snapshot.files).map(([name, data]) => [path.join(snapshot.directory, name), data.toString()]))

async function list({file, text, options}: Asked, others: Record<string, string>, scripts: boolean, signal: AbortSignal): Promise<Outline> {
  const args = ['functions', ...(scripts ? ['--build-scripts'] : []), '--visible', file]
  return parsed(await process_.run(tool(options, args), JSON.stringify({...others, [file]: text}), signal))
}

async function outline({file, text, options, signal}: {file: string, text: string, options: Options, signal: AbortSignal}): Promise<Outline> {
  const from = {file, text, options}, found = await list(from, {}, false, signal)
  asked.set(found, from)
  return found
}

// A build script can decide which modules a crate has. An outline is asked for at every pause in typing, and runs none.
// So if the person chose to run the scripts, the first snapshot asks for the list once more, as a check reads the crate.
async function capture({outline}: {outline: Outline}) {
  let now = renewed.get(outline) ?? outline
  const from = asked.get(outline), place = path.join(now.folder, now.file), others = old.get(place)
  const scripts = !!from?.options.buildScripts
  if (from && (others || scripts && !renewed.has(outline))) {
    now = await list(from, others ?? {}, scripts, AbortSignal.timeout(scripts ? 600_000 : 60_000))
    renewed.set(outline, now)
    old.delete(place)
  }
  return {directory: now.folder, file: now.file, names: now.files}
}

async function check({snapshot, options, signal, progress}: Question): Promise<Report> {
  const report: Report = parsed(await process_.run(tool(options, ['check', ...(options.fresh ? ['--fresh'] : []), ...(options.ends ? ['--ends'] : []), ...(options.examples ? ['--examples'] : []), ...(options.buildScripts ? ['--build-scripts'] : []), '--json', '--listed', '--progress', '--visible', path.join(snapshot.directory, snapshot.file)]),
    JSON.stringify(shown(snapshot)), signal, line => {
      try {
        const {round} = JSON.parse(line)
        if (round) progress(round === 1 ? 'Asking Rattle about each function' : 'Checking the callers again, round ' + round)
      } catch { /* not a progress line */ }
    }))
  // A stale file list also has a report, but no verification. Let read() refresh the list in that case.
  if (options.fresh && !report.refused.length && (report.verification?.fresh !== true || report.verification.cache_hits !== 0))
    throw Error('Rox did not confirm that it bypassed its saved answers. Check the Rox version.')
  return report
}

function judge(found: FunctionVerdict): [Verdict, string] {
  const [verdict, sentence] = answer(found)
  const asks = found.rules.some(rule => rule.proved === 'callers')
  return [verdict, asks && sentence.startsWith('safe') ? sentence.replace('safe', 'safe for callers that meet its `requires`') : sentence]
}

// The verdict and the line for a function. rox/src/verdicts.rs says the same, and rox/tests/verdicts.json holds both to it.
function answer(found: FunctionVerdict): [Verdict, string] {
  const broken = found.rules.find(rule => rule.tested?.broken)?.tested?.broken
  const wrong = broken ? 'a rule is wrong after `' + broken + '`' : ''
  if (found.safe !== 'yes' && found.safe !== 'yes, if') {
    return wrong ? ['refuted', wrong] : found.safe === 'no' ? ['open', 'not proved safe'] : ['unknown', 'not confirmed']
  }
  const [verdict, sentence] = sure(found, wrong)
  if (found.safe === 'yes') return [verdict, sentence]
  return [verdict === 'proved' ? 'partial' : verdict, sentence.replace('safe', 'safe if those set aside are')]
}

// The same for a function that is safe.
function sure(found: FunctionVerdict, wrong: string): [Verdict, string] {
  const rule = (proved: RuleVerdict['proved']) => found.rules.some(each => ruleAnswer(each) === proved)
  // A call that Rox ran breaks the rule, so anybody can try it.
  if (wrong) return ['refuted', 'safe, but ' + wrong]
  if (rule('no')) return ['open', 'safe, but a rule isn\'t proved']
  if (found.panics === 'may') return ['partial', found.example ? 'safe, panics on `' + found.example.call + '`' : 'safe, may panic']
  if (found.panics === 'unknown') return ['unknown', 'safe, panics not confirmed']
  if (rule('unknown')) return ['unknown', 'safe, but a rule isn\'t confirmed']
  // A newer Rox may use words that this editor doesn't know. An unfamiliar answer isn't a proof.
  const verdict = found.ends === 'yes' || found.ends === 'not asked' ? 'proved' : 'partial'
  const ends = found.ends === 'yes' ? ', always ends' : found.ends === 'not asked' ? '' :
    found.ends === 'no' ? ', may not end' : ', ends not confirmed'
  if (found.panics === 'never') return [verdict, 'safe, never panics' + ends]
  if (found.panics === 'only when its rule says') {
    const panic = found.rules.find(each => each.proved === 'yes' && each.text.startsWith('panics'))
    return panic ? [verdict, 'safe, ' + panic.text + ends] : ['unknown', 'safe, panics not confirmed']
  }
  throw Error('Rox gave a verdict that this extension doesn\'t know.')
}

const RULES = {
  yes: {icon: 'pass', detail: 'Proved'},
  no: {icon: 'circle-slash', detail: 'Not proved'},
  unknown: {icon: 'question', detail: 'Not confirmed'},
  callers: {icon: 'references', detail: 'Each caller has to meet it'},
  'not asked': {icon: 'circle-outline', detail: 'Read when rox.ends is on'}
}
// Use the same answer in the rule's row and in the verdict on the function.
function ruleAnswer({proved}: RuleVerdict): RuleVerdict['proved'] {
  return typeof proved === 'string' && Object.hasOwn(RULES, proved) ? proved : 'unknown'
}
// What came of running a function whose rule isn't proved.
function tested({tested}: RuleVerdict): {icon?: string, detail?: string} {
  if (tested?.broken) return {icon: 'error', detail: 'Wrong after ' + tested.broken}
  return tested?.held ? {detail: 'Tested on ' + tested.held + ' random calls, not proved'} : {}
}
const LISTED = {proved: 'pass', partial: 'warning', refuted: 'error', open: 'circle-slash', unknown: 'question'}

function runRows(report: Report): Row[] {
  const run = report.verification
  if (!run) return []
  if (typeof run.fresh !== 'boolean' || ![run.cache_hits, run.prover_batches].every(n => Number.isSafeInteger(n) && n >= 0)
      || (run.fresh && run.cache_hits !== 0)) throw Error('Rox gave inconsistent information about saved answers.')
  return [{label: 'This check', icon: 'history', detail: run.fresh ? 'Saved answers bypassed' : 'Saved answers allowed', children: [
    {label: 'Rattle', icon: 'tools', detail: run.rattle, tooltip: 'Prover archive SHA-256: ' + run.prover_sha256},
    {label: 'Target', icon: 'device-desktop', detail: report.target},
    {label: 'Features', icon: 'list-unordered', detail: report.features?.join(', ') || 'None'},
    {label: 'Batches sent to Rattle', icon: 'play', detail: String(run.prover_batches)},
    {label: 'Saved answers loaded', icon: 'archive', detail: String(run.cache_hits), tooltip: 'Includes speculative copies. Reuse gives no new proof date.'}
  ]}]
}

function read(report: Report, snapshot: Pick<Snapshot, 'file' | 'files'> & Partial<Pick<Snapshot, 'directory'>>): Result<Judged> {
  if (report.format !== 'rox-check-1') throw Error('This extension needs another version of Rox.')
  const names = Object.keys(snapshot.files)
  const more = Object.keys(report.sources).find(name => !Object.hasOwn(snapshot.files, name)), less = names.find(name => !Object.hasOwn(report.sources, name))
  if (more !== undefined || less !== undefined) {
    // The list of the crate's files was old. The next snapshot asks for it again, with the text that was shown this time.
    if (snapshot.directory !== undefined) old.set(path.join(snapshot.directory, snapshot.file), shown({directory: snapshot.directory, files: snapshot.files}))
    const which = more !== undefined ? more + ' is a file of the crate now' : less + ' is no file of the crate now'
    throw Error('Rox checked other files than the ones shown here: ' + which + '. Verify again.')
  }
  if (!names.every(name => report.sources[name] === hash(snapshot.files[name]))) throw Error('Rox checked other files than the ones shown here. Verify again.')
  const functions: Record<string, Judged> = {}, problems: Problem[] = [], others: Row[] = []
  for (const found of report.functions) {
    // Older CLIs could omit refused rules from an otherwise green function.
    // Keep the diagnostic and individual answers, but withhold approval.
    const incomplete = report.refused.length > 0 && (report.verdicts_error !== undefined || report.refused.some(item => item.file === found.file))
    const [answer, detail] = judge(found)
    const verdict = incomplete && answer === 'proved' ? 'unknown' : answer
    const sentence = incomplete ? 'Incomplete check · inspect refused inputs' : detail
    const place: Place = {file: found.file, line: found.line}
    const reasons = found.reasons.map(reason => ({label: reason.message, icon: found.safe === 'no' ? 'error' : 'warning',
      detail: 'Line ' + reason.line, tooltip: reason.goal, place: {file: found.file, line: reason.line}}))
    const rules = found.rules.map(rule => ({label: rule.text, ...RULES[ruleAnswer(rule)], ...tested(rule), place: {file: found.file, line: rule.line}}))
    const shown: Row[] = found.example ? [{label: found.example.call, icon: 'debug-alt', detail: 'Ran it: ' + found.example.message,
      place: found.example.file ? {file: found.example.file, line: found.example.line!} : place}] : []
    const rows: Row[] = [...rules, ...shown, ...reasons]
    if (found.assumes_type_parameters && found.panics === 'never') {
      rows.push({label: 'Its type parameters\' methods don\'t panic', icon: 'info', detail: 'Assumed'})
    }
    for (const reason of found.reasons) {
      problems.push({message: found.name + ': ' + reason.message, place: {file: found.file, line: reason.line}, severe: found.safe === 'no', code: 'rox'})
    }
    if (found.file === snapshot.file) functions[found.id] = {verdict, sentence, place, rows, promise: incomplete ? null : found.promise}
    others.push({label: found.name, detail: sentence, place, icon: LISTED[verdict]})
  }
  for (const item of report.refused) {
    problems.push({message: item.message, place: {file: item.file, line: item.line}, severe: true, code: 'rox'})
  }
  const stopped = report.refused.map(item => ({label: item.message, icon: 'error', detail: item.file + ' · ' + item.line, place: {file: item.file, line: item.line}}))
  const rows: Row[] = [
    ...runRows(report),
    ...(stopped.length ? [{label: 'Rox stopped here', icon: 'error', children: stopped, open: true}] : []),
    ...(report.aside?.length ? [{label: 'Set aside', icon: 'eye-closed', open: true, children: report.functions
      .filter(f => report.aside!.some(a => a.file === f.file && a.id === f.id)).map((f): Row => ({label: f.name, icon: 'question', detail: 'Taken to be safe', place: {file: f.file, line: f.line}}))
      .concat(report.aside.filter(a => a.line || a.crate).map(a => ({label: a.id, icon: 'question', detail: 'Taken to be right', ...(a.line ? {place: {file: a.file, line: a.line}} : {})})))}] : []),
    {label: 'Every function in this crate', icon: 'symbol-function', children: others},
    ...report.notes.map(note => ({label: note, icon: 'info', tooltip: note})),
    {label: 'What this covers', icon: 'info', detail: '', children: [
      {label: 'Rattle\'s build of the code', icon: 'info', detail: 'Not rustc\'s'},
      {label: 'Stack and memory', icon: 'eye-closed', detail: 'Not covered'},
      ...(report.functions.some(f => f.ends !== 'not asked') ? [] : [{label: 'Endless loops', icon: 'eye-closed', detail: 'Covered when rox.ends is on'}]),
      {label: 'Rattle is a research preview', icon: 'info', detail: 'It has known holes'}]}]
  const result = {functions, problems, rows}
  reports.set(result, report)
  return result
}

// A person reads the signature, the rules and the types that they lead to.
function rule(result: Result<Judged>, id: string): Rule | undefined {
  const promise = result.functions[id]?.promise
  if (!promise) return
  const {digest, ...contract} = promise
  return {digest, contract, title: promise.rules.join(' · '), rows: [
    {label: promise.signature, icon: 'symbol-method', tooltip: promise.signature},
    ...promise.rules.map(label => ({label, icon: 'symbol-boolean'})),
    ...Object.entries(promise.types).map(([name, fields]) => ({label: name, icon: 'symbol-structure',
      detail: Object.entries(fields).map(([field, type]) => field + ': ' + type).join(', ')}))]}
}


// `rox setup` downloads the prover if need be, and has it prove a small function.
async function setup({options, signal, progress}: {options: Options, signal: AbortSignal, progress: (message: string) => void}): Promise<Row[]> {
  const {status, err} = await process_.run(tool(options, ['setup']), '', signal, progress)
  if (status !== 0) throw Error(err.trim().split('\n').at(-1)?.replace(/^rox: /, '') || 'Rox stopped without saying why.')
  const cargo = await process_.run({...tool(options, []), command: 'cargo', args: ['--version']}, '', signal).then(({status, out}) => status === 0 ? out.trim() : '', () => '')
  signal.throwIfAborted()
  return [
    {label: 'The prover works', icon: 'pass', detail: 'It proved a small function'},
    cargo ? {label: 'Cargo', icon: 'pass', detail: cargo} : {label: 'Cargo isn\'t here', icon: 'warning', detail: 'Rox needs it for a project, but not for a single file'}]
}

export const adapter = {
  commands: tools => continuous(tools, tool),
  id: 'rox', name: 'Rox', extension: '.rs', example: 'example/tank.rs', outline, capture, check, read, rule, setup, dispose: () => old.clear(),
} satisfies Adapter<Outline, Report, Judged>
