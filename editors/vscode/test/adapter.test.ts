import assert from 'node:assert/strict'
import fs from 'node:fs'
import path from 'node:path'
import test from 'node:test'
import {adapter} from '../adapter.ts'
import {manifest} from '../core/manifest.ts'
import {hash} from '../core/text.ts'
import {checked} from '../core/verdicts.ts'
import type {FunctionVerdict, Report} from '../report.ts'

const source = 'fn f() {}'
const snapshot = {file: 'a.rs', files: {'a.rs': Buffer.from(source)}}
const verdict = (more: Partial<FunctionVerdict> = {}): FunctionVerdict => ({file: 'a.rs', name: 'f', id: 'f', line: 1, end_line: 1, safe: 'yes', panics: 'never', reasons: [], rules: [], ends: 'not asked', promise: null, ...more})
const report = (...functions: FunctionVerdict[]): Report => ({format: 'rox-check-1', sources: {'a.rs': hash(source)}, functions, refused: [], notes: []})
const read = (more: Partial<FunctionVerdict>) => checked(adapter.read(report(verdict(more)), snapshot), 'f').functions.f

test('each answer has its verdict and words', () => {
  const rule = {line: 1, text: 'panics only when a == 0', proved: 'yes'} as const
  const cases: [Partial<FunctionVerdict>, string, string][] = [
    [{}, 'proved', 'safe, never panics'],
    [{panics: 'only when its rule says', rules: [rule]}, 'proved', 'safe, panics only when a == 0'],
    [{ends: 'yes'}, 'proved', 'safe, never panics, always ends'],
    [{ends: 'no'}, 'partial', 'safe, never panics, may not end'],
    [{rules: [{...rule, text: 'decreases n', proved: 'not asked'}]}, 'proved', 'safe, never panics'],
    [{panics: 'may'}, 'partial', 'safe, may panic'],
    [{panics: 'unknown'}, 'unknown', 'safe, panics not confirmed'],
    [{rules: [{...rule, proved: 'no'}]}, 'open', 'safe, but a rule isn\'t proved'],
    [{rules: [{...rule, proved: 'unknown'}]}, 'unknown', 'safe, panics not confirmed'],
    [{safe: 'no', panics: 'unknown'}, 'open', 'not proved safe'],
    [{safe: 'yes, if'}, 'partial', 'safe if those set aside are, never panics'],
    [{safe: 'yes, if', panics: 'may'}, 'partial', 'safe if those set aside are, may panic'],
    [{rules: [{...rule, text: 'requires a > 0', proved: 'callers'}]}, 'proved', 'safe for callers that meet its `requires`, never panics'],
    [{safe: 'no', rules: [{...rule, text: 'requires a > 0', proved: 'callers'}]}, 'open', 'not proved safe'],
    [{safe: 'unknown', panics: 'unknown'}, 'unknown', 'not confirmed'],
    // Nothing is proved about a function that isn't known to be safe, whatever else the report says.
    [{safe: 'unknown', panics: 'never'}, 'unknown', 'not confirmed']]
  for (const [more, expected, sentence] of cases) {
    const found = read(more)
    assert.deepEqual([found.verdict, found.sentence], [expected, sentence])
  }
  assert.throws(() => read({panics: 'sometimes' as 'may'}), /doesn't know/)
})

test('a report about other files is refused', () => {
  assert.throws(() => adapter.read(report(verdict()), {file: 'a.rs', files: {'a.rs': Buffer.from('fn g() {}')}}), /other files/)
  assert.throws(() => adapter.read(report(verdict()), {file: 'a.rs', files: {...snapshot.files, 'b.rs': Buffer.from('')}}), /other files/)
  assert.throws(() => adapter.read({...report(verdict()), format: 'rox-check-2' as 'rox-check-1'}, snapshot), /another version/)
})

test('a rule comes with what has to be read', () => {
  const promise = {digest: 'd', signature: 'fn f ( p : P )', rules: ['ensures result == p.x'], types: {P: {x: 'u32'}}}
  const result = adapter.read(report(verdict({promise})), snapshot)
  assert.deepEqual(adapter.rule(result, 'f')!.rows.map(r => r.label), ['fn f ( p : P )', 'ensures result == p.x', 'P'])
  assert.equal(adapter.rule(adapter.read(report(verdict()), snapshot), 'f'), undefined)
})

test('package.json is up to date', () => {
  const at = (name: string) => JSON.parse(fs.readFileSync(path.join(import.meta.dirname, '..', name), 'utf8'))
  assert.deepEqual(at('package.json'), manifest(at('manifest.json')), 'run node build.ts --manifest')
})

test('a rule that isn\'t proved says what testing it gave', () => {
  const rule = {line: 1, text: 'ensures result <= 9', proved: 'no'} as const
  const detail = (tested?: {held: number | null, broken: string | null}) => read({rules: [{...rule, tested}]})?.rows?.[0]?.detail
  assert.equal(detail(), 'Not proved')
  assert.equal(detail({held: 40, broken: null}), 'Tested on 40 random calls, not proved')
  assert.equal(detail({held: null, broken: 'f(1)'}), 'Wrong after f(1)')
})
