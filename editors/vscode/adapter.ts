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

function parsed({out, err}: process_.Ended) {
  try {
    return JSON.parse(out)
  } catch {
    throw Error(err.split('\n').filter(line => line && !line.startsWith('{')).join('\n').slice(-1600).trim() || 'Rox stopped without a report.')
  }
}

async function outline({file, text, options, signal}: {file: string, text: string, options: Options, signal: AbortSignal}): Promise<Outline> {
  return parsed(await process_.run(tool(options, ['functions', '--visible', file]), JSON.stringify({[file]: text}), signal))
}

const capture = ({outline}: {outline: Outline}) => ({directory: outline.folder, file: outline.file, names: outline.files})

async function check({snapshot, options, signal, progress}: Question): Promise<Report> {
  const visible = Object.fromEntries(Object.entries(snapshot.files).map(([name, data]) => [path.join(snapshot.directory, name), data.toString()]))
  return parsed(await process_.run(tool(options, ['check', ...(options.ends ? ['--ends'] : []), ...(options.examples ? ['--examples'] : []), ...(options.buildScripts ? ['--build-scripts'] : []), '--json', '--progress', '--visible', path.join(snapshot.directory, snapshot.file)]),
    JSON.stringify(visible), signal, line => {
      try {
        const {round} = JSON.parse(line)
        if (round) progress(round === 1 ? 'Asking Rattle about each function' : 'Checking the callers again, round ' + round)
      } catch { /* not a progress line */ }
    }))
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
  const rule = (proved: RuleVerdict['proved']) => found.rules.some(each => each.proved === proved)
  // A call that Rox ran breaks the rule, so anybody can try it.
  if (wrong) return ['refuted', 'safe, but ' + wrong]
  if (rule('no')) return ['open', 'safe, but a rule isn\'t proved']
  if (found.panics === 'may') return ['partial', found.example ? 'safe, panics on `' + found.example.call + '`' : 'safe, may panic']
  if (found.panics === 'unknown') return ['unknown', 'safe, panics not confirmed']
  if (rule('unknown')) return ['unknown', 'safe, but a rule isn\'t confirmed']
  // It was asked whether the function ends, and that isn't proved.
  const verdict = found.ends === 'no' || found.ends === 'unknown' ? 'partial' : 'proved'
  const ends = {yes: ', always ends', no: ', may not end', unknown: ', ends not confirmed', 'not asked': ''}[found.ends] ?? ''
  if (found.panics === 'never') return [verdict, 'safe, never panics' + ends]
  if (found.panics === 'only when its rule says') return [verdict, 'safe, ' + (found.rules.find(each => each.text.startsWith('panics'))?.text ?? '') + ends]
  throw Error('Rox gave a verdict that this extension doesn\'t know.')
}

const RULES = {
  yes: {icon: 'pass', detail: 'Proved'},
  no: {icon: 'circle-slash', detail: 'Not proved'},
  unknown: {icon: 'question', detail: 'Not confirmed'},
  callers: {icon: 'references', detail: 'Each caller has to meet it'},
  'not asked': {icon: 'circle-outline', detail: 'Read when rox.ends is on'}
}
// What came of running a function whose rule isn't proved.
function tested({tested}: RuleVerdict): {icon?: string, detail?: string} {
  if (tested?.broken) return {icon: 'error', detail: 'Wrong after ' + tested.broken}
  return tested?.held ? {detail: 'Tested on ' + tested.held + ' random calls, not proved'} : {}
}
const LISTED = {proved: 'pass', partial: 'warning', refuted: 'error', open: 'circle-slash', unknown: 'question'}

function read(report: Report, snapshot: Pick<Snapshot, 'file' | 'files'>): Result<Judged> {
  if (report.format !== 'rox-check-1') throw Error('This extension needs another version of Rox.')
  const names = Object.keys(snapshot.files)
  if (Object.keys(report.sources).length !== names.length || !names.every(name => report.sources[name] === hash(snapshot.files[name]))) {
    throw Error('Rox checked other files than the ones shown here. Verify again.')
  }
  const functions: Record<string, Judged> = {}, problems: Problem[] = [], others: Row[] = []
  for (const found of report.functions) {
    const [verdict, sentence] = judge(found)
    const place: Place = {file: found.file, line: found.line}
    const reasons = found.reasons.map(reason => ({label: reason.message, icon: found.safe === 'no' ? 'error' : 'warning',
      detail: 'Line ' + reason.line, tooltip: reason.goal, place: {file: found.file, line: reason.line}}))
    const rules = found.rules.map(rule => ({label: rule.text, ...RULES[rule.proved], ...tested(rule), place: {file: found.file, line: rule.line}}))
    const shown: Row[] = found.example ? [{label: found.example.call, icon: 'debug-alt', detail: 'Ran it: ' + found.example.message,
      place: found.example.file ? {file: found.example.file, line: found.example.line!} : place}] : []
    const rows: Row[] = [...rules, ...shown, ...reasons]
    if (found.assumes_type_parameters && found.panics === 'never') {
      rows.push({label: 'Its type parameters\' methods don\'t panic', icon: 'info', detail: 'Assumed'})
    }
    for (const reason of found.reasons) {
      problems.push({message: found.name + ': ' + reason.message, place: {file: found.file, line: reason.line}, severe: found.safe === 'no', code: 'rox'})
    }
    if (found.file === snapshot.file) functions[found.id] = {verdict, sentence, place, rows, promise: found.promise}
    others.push({label: found.name, detail: sentence, place, icon: LISTED[verdict]})
  }
  for (const item of report.refused) {
    problems.push({message: item.message, place: {file: item.file, line: item.line}, severe: true, code: 'rox'})
  }
  const stopped = report.refused.map(item => ({label: item.message, icon: 'error', detail: item.file + ' · ' + item.line, place: {file: item.file, line: item.line}}))
  const rows: Row[] = [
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
  return {functions, problems, rows}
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

export const adapter = {id: 'rox', name: 'Rox', extension: '.rs', example: 'example/tank.rs', outline, capture, check, read, rule, setup} satisfies Adapter<Outline, Report, Judged>
