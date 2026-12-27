// Reads a report in the format `verdicts-1`, and refuses one that contradicts itself. COMMON.md describes it.
import {portable} from '../approvals.ts'
import type {Verdict} from '../types.ts'
import {verdicts} from '../verdicts.ts'

interface Asked {text: string, verdict: Verdict}
interface Why {cause: string, message: string, file: string, line: number, waitsFor?: string}
interface Judged {file: string, function: string, line: number, verdict: Verdict, given: string[], asked: Asked[], why: Why[]}

export function read(text: string): Judged[] {
  const {format, tool, unit = 'one', functions} = JSON.parse(text)
  if (format !== 'verdicts-1' || ![tool, unit].every(name => name && typeof name === 'string') || !Array.isArray(functions)) throw Error('This is something else.')
  const seen = new Set<string>()
  for (const {file, function: name, line, verdict, given, asked, why} of functions as Judged[]) {
    const wrong = (what: string) => Error(`${file} ${name}: ${what}.`)
    const places = [{file, line}, ...why]
    if (!places.every(at => portable(at.file) && Number.isInteger(at.line) && at.line > 0)) throw wrong('a place that means nothing elsewhere')
    if (![verdict, ...asked.map(rule => rule.verdict)].every(each => Object.hasOwn(verdicts, each))) throw wrong('an unknown verdict')
    if (![...given, ...asked.map(rule => rule.text), ...why.flatMap(each => [each.cause, each.message, each.waitsFor ?? 'nothing'])].every(Boolean)) throw wrong('an empty text')
    if (verdict === 'proved' && (why.length || asked.some(rule => rule.verdict !== 'proved'))) throw wrong('proved, and also not')
    if (verdict !== 'proved' && !why.length) throw wrong('no reason')
    const key = JSON.stringify([file, name])
    if (seen.has(key)) throw wrong('two verdicts')
    seen.add(key)
  }
  return functions
}

// The functions without a verdict, by cause or by what they wait for. One that waits for two of them counts for both.
export function waits(functions: Judged[], by: 'cause' | 'waitsFor' = 'cause'): [what: string, functions: number][] {
  const counts = new Map<string, number>()
  for (const {verdict, why} of functions) {
    if (verdict !== 'unknown') continue
    for (const what of new Set(why.map(each => each[by]))) if (what) counts.set(what, (counts.get(what) || 0) + 1)
  }
  return [...counts].sort(([a, m], [b, n]) => n - m || (a < b ? -1 : 1))
}
