import assert from 'node:assert/strict'
import fs from 'node:fs'
import path from 'node:path'
import {test} from 'node:test'

interface Rule {match?: string, begin?: string, end?: string, include?: string, name?: string, comment?: string, patterns?: Rule[]}
const folder = path.join(import.meta.dirname, '../syntaxes')
const grammar = JSON.parse(fs.readFileSync(path.join(folder, 'blood.tmLanguage.json'), 'utf8')) as {scopeName: string, repository: Record<string, Rule>}
const rules = (rule: Rule): Rule[] => [rule, ...(rule.patterns || []).flatMap(rules)]
const all = Object.values(grammar.repository).flatMap(rules)
const word = (text: string, scope: string) => all.some(r => r.name?.startsWith(scope) && r.match && new RegExp(r.match).exec(text))

test('each rule can be read and each name exists', () => {
  assert.equal(grammar.scopeName, 'source.blood')
  for (const rule of all) {
    // The end of a raw string refers to its beginning.
    for (const text of [rule.match, rule.begin]) if (text) new RegExp(text)
    if (rule.include) assert(rule.include.slice(1) in grammar.repository, rule.include)
  }
  JSON.parse(fs.readFileSync(path.join(folder, 'blood.language-configuration.json'), 'utf8'))
})

test('the words that Blood reserves are keywords', () => {
  // Those that Blood 0.0.25 refuses as the name of a local.
  for (const w of 'move mut let const struct enum match is if else for while loop break continue return test priv fn'.split(' ')) {
    assert(word(`${w} x`, 'keyword') || word(`${w} x`, 'storage'), w)
  }
  for (const w of ['requires', 'ensures']) assert(word(`${w} x`, 'keyword.other.contract'), w)
})

test('a word that means something only in its place is a name elsewhere', () => {
  assert(word('fn f() fails { Bad }', 'keyword.other.effect'))
  for (const text of ['k.needs', 'needs = 1', 'let fails: u32 = 1']) assert(!word(text, 'keyword.other.effect'), text)
  for (const text of ['k.scope', 'scope = 1', 'check(x)', 's.try.x']) assert(!word(text, 'keyword.control'), text)
})
