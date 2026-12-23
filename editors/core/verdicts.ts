import type {Found, Result, Standing, Verdict} from './types.ts'

// The five verdicts, and how an editor shows each. COMMON.md says what they mean.
export const verdicts: Record<Verdict, {icon: string}> = {
  proved: {icon: 'verified-filled'},
  partial: {icon: 'warning'},
  refuted: {icon: 'error'},
  open: {icon: 'circle-slash'},
  unknown: {icon: 'question'}
}

// How the title and the links show a result. An approval that no longer holds comes before the verdict.
export function headline(found: Pick<Found, 'verdict' | 'sentence'>, standing: Standing) {
  if (standing === 'changed') return {icon: 'warning', sentence: 'approved rule changed'}
  if (standing === 'removed') return {icon: 'warning', sentence: 'approved rule is gone'}
  // A failure is news of its own. A success must not hide that nobody compared the rule.
  if (standing === 'unknown' && ['proved', 'partial'].includes(found.verdict)) return {icon: 'warning', sentence: 'approved rule not compared'}
  return {icon: verdicts[found.verdict].icon, sentence: found.sentence}
}

// Refuse what an adapter gives unless every part of it has a known meaning.
export function checked<R extends Pick<Result, 'functions'>>(result: R, id: string): R {
  for (const [name, found] of Object.entries(result.functions)) {
    if (!Object.hasOwn(verdicts, found.verdict) || typeof found.sentence !== 'string') throw Error('There is no clear verdict for ' + name + '.')
  }
  if (!Object.hasOwn(result.functions, id)) throw Error('The check gave no verdict for ' + id + '.')
  return result
}

// What a check says of each of these functions. One that it says nothing about counts too, or a file could look better than it is.
export function each<I extends {id: string}, F extends Pick<Found, 'verdict' | 'sentence'>>(items: I[], functions: Record<string, F>) {
  const missing: Pick<Found, 'verdict' | 'sentence'> = {verdict: 'unknown', sentence: 'no verdict'}
  return items.map(item => {
    const has = Object.hasOwn(functions, item.id)
    return {...item, has, found: has ? functions[item.id] : missing}
  })
}

// The verdict on several functions is the least good of theirs.
export function summary(all: Pick<Found, 'verdict'>[]) {
  const order: Verdict[] = ['refuted', 'open', 'unknown', 'partial', 'proved']
  const verdict = order.find(each => all.some(found => found.verdict === each)) || 'unknown'
  return {verdict, sentence: all.filter(found => found.verdict === 'proved').length + ' of ' + all.length + ' proved'}
}
