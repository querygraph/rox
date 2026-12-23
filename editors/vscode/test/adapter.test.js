'use strict'

const test = require('node:test')
const assert = require('node:assert/strict')
const fs = require('node:fs')
const adapter = require('../adapter')
const {hash} = require('../core/text')
const {checked} = require('../core/verdicts')
const {manifest} = require('../core/manifest')

const source = 'fn f() {}'
const snapshot = {file: 'a.rs', files: {'a.rs': Buffer.from(source)}}
const verdict = more => ({file: 'a.rs', name: 'f', id: 'f', line: 1, end_line: 1, safe: 'yes', panics: 'never', reasons: [], rules: [], ends: 'not asked', promise: null, ...more})
const report = (...functions) => ({format: 'rox-check-1', sources: {'a.rs': hash(source)}, functions, refused: [], notes: []})
const read = more => checked(adapter.read(report(verdict(more)), snapshot), 'f').functions.f

test('each answer has its verdict and words', () => {
  const rule = {line: 1, text: 'panics only when a == 0', proved: 'yes'}
  for (const [more, expected, sentence] of [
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
    [{safe: 'unknown', panics: 'unknown'}, 'unknown', 'not confirmed'],
    // Nothing is proved about a function that isn't known to be safe, whatever else the report says.
    [{safe: 'unknown', panics: 'never'}, 'unknown', 'not confirmed']]) {
    const found = read(more)
    assert.deepEqual([found.verdict, found.sentence], [expected, sentence])
  }
  assert.throws(() => read({panics: 'sometimes'}), /doesn't know/)
})

test('a report about other files is refused', () => {
  assert.throws(() => adapter.read(report(verdict()), {file: 'a.rs', files: {'a.rs': Buffer.from('fn g() {}')}}), /other files/)
  assert.throws(() => adapter.read(report(verdict()), {file: 'a.rs', files: {...snapshot.files, 'b.rs': Buffer.from('')}}), /other files/)
  assert.throws(() => adapter.read({...report(verdict()), format: 'rox-check-2'}, snapshot), /another version/)
})

test('a rule comes with what has to be read', () => {
  const promise = {digest: 'd', signature: 'fn f ( p : P )', rules: ['ensures result == p.x'], types: {P: {x: 'u32'}}}
  const result = adapter.read(report(verdict({promise})), snapshot)
  assert.deepEqual(adapter.rule(result, 'f').rows.map(r => r.label), ['fn f ( p : P )', 'ensures result == p.x', 'P'])
  assert.equal(adapter.rule(adapter.read(report(verdict()), snapshot), 'f'), undefined)
})

test('package.json is up to date', () => {
  const at = name => JSON.parse(fs.readFileSync(require.resolve('../' + name), 'utf8'))
  assert.deepEqual(at('package.json'), manifest(at('manifest.json')), 'run node build.js --manifest')
})
