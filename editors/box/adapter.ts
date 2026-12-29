// What the shared editor needs to know about Blood and Box.
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import * as process_ from './core/process.ts'
import {hash} from './core/text.ts'
import type {Adapter, Options, Problem, Question, Result, Row, Rule, Snapshot, Tools, Verdict} from './core/types.ts'
import type {Judged, Outline, Report} from './report.ts'

function tool(options: Options, args: string[]): process_.Tool {
  const command = options.executable || path.join(options.extension, 'tool', 'bin', 'box')
  if (!path.isAbsolute(command)) throw Error('Choose an absolute path for box.executable.')
  const blood = options.blood || ''
  if (typeof blood !== 'string' || (blood && !path.isAbsolute(blood))) throw Error('Choose an absolute path for box.blood.')
  // An editor started from the Dock doesn't have the shell's search path.
  const folders = [...(process.env.PATH || '').split(path.delimiter), path.join(os.homedir(), '.local/bin'), '/opt/homebrew/bin', '/usr/local/bin', '/usr/bin', '/bin']
  const env = {...process.env, PATH: [...new Set(folders.filter(p => path.isAbsolute(p)))].join(path.delimiter), ...(blood ? {BOX_BLOOD: blood} : {})}
  return {command, args, env, cwd: options.cwd}
}

// What Box wrote for people, without its name at the start of each line.
const complaint = (err: string) => err.split('\n').map(line => line.replace(/^box: /, '')).filter(Boolean).join('\n').slice(-1600).trim()

export function parsed({out, err, status}: process_.Ended, check = false) {
  // Box also uses 2 to explain an unavailable compiler. Keep only an explicit, entirely unknown report then.
  try {
    const report = JSON.parse(out)
    if (status === 0 || (check && status === 1)) return report
    if (check && status === 2 && report.format === 'box-check-1' && report.said &&
        report.verdicts?.functions?.every((f: Report['verdicts']['functions'][number]) =>
          f.verdict === 'unknown' && f.asked.every(q => q.verdict === 'unknown'))) return report
  } catch {
    // Show Box's own complaint below.
  }
  throw Error(complaint(err) || 'Box stopped without a report.')
}

async function outline({file, text, options, signal}: {file: string, text: string, options: Options, signal: AbortSignal}): Promise<Outline> {
  const list = parsed(await process_.run(tool(options, ['functions', '--visible', file]), JSON.stringify({[file]: text}), signal))
  if (list?.format !== 'box-functions-1') throw Error('This extension needs another version of Box.')
  return list
}

/** The Blood files under a package's folder, as Box lists them: nothing whose name begins with a dot, and no link is followed. */
export function bloodFiles(folder: string, from = ''): string[] {
  return fs.readdirSync(path.join(folder, from), {withFileTypes: true}).flatMap(entry => {
    if (entry.name.startsWith('.')) return []
    const name = from ? from + '/' + entry.name : entry.name
    return entry.isDirectory() ? bloodFiles(folder, name) : entry.isFile() && name.endsWith('.blood') ? [name] : []
  }).sort()
}

// A check is about every Blood file of the package. They are listed now, since the list in an outline can be older than a new file.
const capture = ({outline}: {outline: Outline}) => ({directory: outline.folder, file: outline.file, names: bloodFiles(outline.folder)})

async function check({snapshot, options, signal, progress}: Question): Promise<Report> {
  // Blood reads the files from the disk, so Box can't show it text that isn't saved.
  if (snapshot.dirty) throw Error('Save the package\'s files first. Blood reads them as they are saved.')
  progress('Asking Blood what it proved')
  // Box ends with another status than 0 for a package that isn't all proved, and still writes its report.
  return parsed(await process_.run(tool(options, ['check', '--json', snapshot.directory]), '', signal), true)
}

// The one question that Blood's listed checks answer.
const SITES = 'the checks that Blood lists in it can\'t fail'
const ASKED: Record<Verdict, {icon: string, detail: string}> = {
  proved: {icon: 'pass', detail: 'Proved'},
  partial: {icon: 'warning', detail: 'Proved in part'},
  refuted: {icon: 'error', detail: 'Wrong'},
  open: {icon: 'circle-slash', detail: 'Not proved'},
  unknown: {icon: 'question', detail: 'No answer'}
}
const LISTED: Record<Verdict, string> = {proved: 'pass', partial: 'warning', refuted: 'error', open: 'circle-slash', unknown: 'question'}

// A static site and a function have different meanings. Count only the sites Blood listed in this file.
function fileSummary(report: Report, file: string) {
  let proved = 0, remaining = 0, unread = 0, empty = 0, listed = 0
  for (const item of report.functions.filter(f => f.file === file)) {
    if (item.checks === undefined) return
    listed++
    if (item.checks === null) unread++
    else {
      proved += item.checks.proved
      remaining += item.checks.remaining
      if (!item.checks.proved && !item.checks.remaining) empty++
    }
  }
  if (!listed) return
  const total = proved + remaining
  return [total ? proved + ' of ' + total + ' listed ' + (total === 1 ? 'check' : 'checks') + ' proved' : '',
    remaining ? remaining + ' at runtime' : '', empty ? empty + ' with no checks' : '', unread ? unread + ' without an answer' : ''].filter(Boolean).join(' · ')
}

function read(report: Report, snapshot: Pick<Snapshot, 'file' | 'files'>): Result<Judged> & {fileSummary?: string} {
  if (report.format !== 'box-check-1' || report.verdicts?.format !== 'verdicts-1' || report.verdicts.tool !== 'box') throw Error('This extension needs another version of Box.')
  const names = Object.keys(snapshot.files)
  if (Object.keys(report.sources).length !== names.length || !names.every(name => report.sources[name] === hash(snapshot.files[name]))) {
    throw Error('Box checked other files than the ones shown here. Verify again.')
  }
  const all = report.verdicts.functions
  if (all.length !== report.functions.length) throw Error('Box\'s report disagrees with itself.')
  const functions: Record<string, Judged> = {}, problems: Problem[] = [], others: Row[] = []
  const seen = new Set<string>()
  all.forEach((found, i) => {
    const key = JSON.stringify([found.file, found.function])
    if (seen.has(key) || !names.includes(found.file) || !found.function || !Number.isSafeInteger(found.line) || found.line < 1 ||
        found.verdict === 'proved' || !Object.hasOwn(LISTED, found.verdict) || found.asked.some(q => q.text !== SITES || !Object.hasOwn(ASKED, q.verdict))) {
      throw Error('Box can prove individual checks only. The report has an invalid function or verdict.')
    }
    seen.add(key)
    const more = report.functions[i]
    if (more.file !== found.file || more.function !== found.function) throw Error('Box\'s report disagrees with itself.')
    const place = {file: found.file, line: found.line}, stops = new Set(more.stops)
    const count = more.checks
    if (stops.size !== more.stops.length || [...stops].some(n => !Number.isInteger(n) || n < 0 || n >= found.why.length)
        || found.why.some(why => !names.includes(why.file) || !Number.isSafeInteger(why.line) || why.line < 1)
        || (count !== undefined && (count === null) !== (found.verdict === 'unknown'))) throw Error('Box\'s report disagrees with itself.')
    if (count) {
      const total = count.proved + count.remaining
      const verdict = count.remaining && !count.proved ? 'open' : 'partial'
      const expected = count.remaining ? 'open' : 'proved'
      if (![count.proved, count.remaining, total].every(n => Number.isSafeInteger(n) && n >= 0)
          || count.remaining !== stops.size || found.verdict !== verdict || found.asked.length !== (total ? 1 : 0)
          || (total && found.asked[0].verdict !== expected)) throw Error('Box\'s counts and verdict disagree.')
    }
    const asked: Row[] = found.asked.map(each => ({label: each.text, ...ASKED[each.verdict]}))
    const given: Row[] = found.given.map(label => ({label, icon: 'references', detail: 'Blood checks it at each call'}))
    const reasons: Row[] = found.why.map((why, at) => ({label: why.message, icon: stops.has(at) ? 'warning' : 'info', detail: 'Line ' + why.line,
      tooltip: why.message, place: {file: why.file, line: why.line}}))
    // A check that Blood didn't prove stays in the program. It is worth a mark at its line, and is no error.
    for (const why of found.why.filter((_, at) => stops.has(at))) {
      problems.push({message: found.function + ': ' + why.message, place: {file: why.file, line: why.line}, severe: false, code: 'box'})
    }
    if (found.file === snapshot.file) functions[found.function] = {verdict: found.verdict, sentence: more.sentence, place, rows: [...asked, ...given, ...reasons], promise: more.promise}
    others.push({label: found.function, detail: more.sentence, place, icon: LISTED[found.verdict]})
  })
  const summary = fileSummary(report, snapshot.file)
  const tests = names.filter(name => /(^|[/_])(tests?|_spec)\.blood$|_(tests|spec)\.blood$/.test(name))
  const rows: Row[] = [
    ...(report.said ? [{label: report.said, icon: 'error', tooltip: report.said}] : []),
    ...(summary ? [{label: snapshot.file, icon: 'list-unordered', detail: summary}] : []),
    {label: 'Every function in this package', icon: 'symbol-function', children: others},
    ...(tests.length ? [{label: 'Test files', icon: 'beaker', detail: 'Verification does not run the tests',
      children: tests.map(file => ({label: file, icon: 'file-code', place: {file, line: 1}}))}] : []),
    {label: 'What this covers', icon: 'info', detail: '', children: [
      {label: 'The checks of arithmetic and of bounds that Blood lists', icon: 'info', detail: 'Blood proves some, and the others stay in the program'},
      {label: 'A `requires` or an `ensures`', icon: 'eye-closed', detail: 'Not proved: Blood checks it while the program runs'},
      {label: 'A function inside an `impl`, or with type parameters', icon: 'eye-closed', detail: 'Blood\'s prover says nothing about it'},
      ...(report.blood ? [{label: report.blood, icon: 'info', detail: 'The Blood that answered'}] : [])]}]
  return {functions, problems, rows, fileSummary: summary}
}

// A person reads the head of the function and its `requires` and `ensures`.
function rule(result: Result<Judged>, id: string): Rule | undefined {
  const promise = result.functions[id]?.promise
  if (!promise) return
  const {digest, ...contract} = promise
  return {digest, contract, title: promise.rules.join(' · '), rows: [
    {label: promise.signature, icon: 'symbol-method', tooltip: promise.signature},
    ...promise.rules.map(label => ({label, icon: 'symbol-boolean'}))]}
}

// `box setup` says which Blood is here, and fails if this Box wasn't tried with it.
async function setup({options, signal, progress}: {options: Options, signal: AbortSignal, progress: (message: string) => void}): Promise<Row[]> {
  progress('Asking Blood for its version')
  const {status, out, err} = await process_.run(tool(options, ['setup']), '', signal)
  if (status !== 0) throw Error(complaint(err) || 'Box stopped without saying why.')
  return out.split('\n').filter(Boolean).map(label => ({label, icon: 'pass'}))
}

// Keep the adapter and the proof reader usable in Node without a VS Code host.
function commands(tools: Tools<Judged>) {
  const handlers = import('./commands.ts').then(m => m.handlers(tools, tool, bloodFiles))
  for (const key of ['proveContract', 'proveWithSpec', 'proveWithLox', 'openProofExample', 'tryBridge', 'replayProof', 'openProof', 'saveReport'] as const) {
    tools.register(key, async () => (await handlers)[key]())
  }
}

export const adapter = {id: 'box', name: 'Box', extension: '.blood', outline, capture, check, read, rule, setup, commands,
  // A package is known by its `package.blood`, so a new one changes which package a file belongs to.
  affectsOutline: (file: string) => path.basename(file) === 'package.blood'} satisfies Adapter<Outline, Report, Judged>
