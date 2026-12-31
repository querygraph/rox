import assert from 'node:assert/strict'
import fs from 'node:fs'
import path from 'node:path'
import test from 'node:test'
import {argumentsFor, checker, checkLog, packingExample, parseProof, summary} from '../antt.ts'
import {hash} from '../core/text.ts'
import {boxTimeout} from '../timeout.ts'
import type {Ended} from '../core/process.ts'

const here = path.join(import.meta.dirname, '../../../box-antt')
function sample(broken = false) {
  const read = (file: string) => fs.readFileSync(path.join(here, 'examples/words', file))
  const source = read('words.blood')
  const files = {'words.blood': broken ? Buffer.from(source.toString().replace('<< 32', '<< 31')) : source, 'package.blood': read('package.blood')}
  const selected = {id: 'words.pair', snapshot: {directory: '/a package', file: 'words.blood', files, dirty: false, watched: new Set<string>()}}
  const verdicts = JSON.parse(fs.readFileSync(path.join(here, 'tests/reports', broken ? 'shift31.json' : 'pair.json'), 'utf8'))
  const claim = (id: string) => ({theorem: 'boxproof.checked_' + id, type: 'boxproof.Goals.Goal_' + id, verdict: id.startsWith('counter_') ? 'refuted' : 'proved'})
  const revision = 'e'.repeat(64)
  const full = {format: 'box-antt-1', version: '0.1.0', selection: 'named Blood definitions', checker: structuredClone(checker), verdicts,
    sources: {'words.blood': hash(files['words.blood']), 'package.blood': hash(files['package.blood'])},
    blood: {version: 'blood 0.0.25 (test)', compiler_sha256: revision, head: revision, roots: revision, bindings: revision},
    definitions: {'words.pair': {binding: revision, project: 'words.pair', claims: [claim('safe_pair'), claim(broken ? 'counter_post_pair' : 'post_pair')]}}}
  const ended = (status = Number(broken)): Ended => ({status, out: JSON.stringify(full), err: ''})
  return {full, selected, ended}
}

test('a kernel timeout stays unknown and the original report remains available', () => {
  const {full, selected, ended} = sample()
  const row = full.verdicts.functions[0]
  row.verdict = 'unknown'
  row.asked = []
  row.why = [{cause: 'AnTT unavailable or refused a proof', message: 'docker exceeded 120 seconds', file: row.file, line: row.line}]
  full.definitions['words.pair'].claims = []
  const parsed = parseProof(ended(2), selected)
  const text = summary({...parsed, inputs: new Map(), directory: '.', inventory: {}})
  assert.ok(text.includes('The check was stopped after 120 seconds, so nothing is said about this claim. Try again when the computer is less busy.'))
  assert.ok(!text.includes('refused a proof'))
  assert.equal(parsed.row.verdict, 'unknown')
  assert.equal(parsed.row.why[0].message, 'docker exceeded 120 seconds')
  assert.deepEqual(parsed.theorems, [])
  assert.throws(() => parseProof(ended(0), selected))
  assert.throws(() => parseProof({out: '', err: 'box: docker exceeded 17 seconds', status: 2}, selected), /stopped after 17 seconds/)
  for (const error of ['a proof was refused', 'otherdocker exceeded 5 seconds', 'docker exceeded x seconds',
    'docker exceeded 3 secondsExtra', 'docker exceeded 2.5 seconds', 'blood exceeded 5 seconds']) {
    assert.equal(boxTimeout(error), undefined)
  }
})

test('the reviewed C++ example accepts its one edit only for a refutation', () => {
  const source = fs.readFileSync(path.join(here, 'examples/bridge/under.cpp'), 'utf8')
  assert.equal(source, fs.readFileSync(path.join(here, '../examples/lessons/cpp/bridge/under.cpp'), 'utf8'))
  const bad = source.replace('<< 32', '<< 31')
  packingExample('FK::under', hash(source), false)
  packingExample('FK::under', hash(bad), true)
  assert.throws(() => packingExample('FK::under', hash(bad), false))
  assert.throws(() => packingExample('FK::other', hash(source)))
  assert.throws(() => packingExample('FK::under', hash(source.replace('<< 32', '<< 30'))))
})

test('the embedded adapter can read the supported Blood 0.0.26 result', () => {
  const {ended, selected, full} = sample()
  full.blood.version = 'blood 0.0.26 (test)'
  assert.deepEqual(parseProof(ended(), selected).theorems, ['safe_pair', 'post_pair'])
  full.blood.version = 'blood 0.0.260'
  assert.throws(() => parseProof(ended(), selected))
})

test('each kernel answer belongs to the selected definition and the saved source', () => {
  for (const bad of [false, true]) {
    const {ended, selected} = sample(bad)
    const parsed = parseProof(ended(), selected)
    assert.equal(parsed.row.verdict, bad ? 'refuted' : 'proved')
    assert.deepEqual(parsed.theorems, ['safe_pair', bad ? 'counter_post_pair' : 'post_pair'])
    const text = summary({...parsed, inputs: new Map(), directory: '.', inventory: {}})
    assert.ok(text.includes(bad ? 'a = 1, b = 0' : 'boxproof.checked_post_pair'))
    assert.throws(() => parseProof(ended(Number(!bad)), selected))
    assert.throws(() => parseProof(ended(), sample(!bad).selected))
  }
})

test('a forged, stale or incomplete positive result never counts', () => {
  const changes: ((value: ReturnType<typeof sample>['full']) => void)[] = [
    r => r.verdicts.tool = 'box', r => r.checker.kernels.pop(), r => r.checker.binaries.reverse(),
    r => r.selection = 'entire package', r => r.verdicts.functions[0].asked[0].text = 'every property',
    r => r.verdicts.functions[0].function = 'words.next', r => r.verdicts.functions[0].asked.pop(),
    r => r.sources['package.blood'] = hash('stale'), r => r.blood.version = 'blood 0.0.250', r => r.blood.version = 'blood 0.0.27',
    r => r.definitions['words.pair'].claims[1].theorem = 'boxproof.checked_safe_pair',
    r => r.definitions['words.pair'].claims.pop(), r => r.definitions['words.pair'].binding = ''
  ]
  for (const change of changes) {
    const {ended, selected, full} = sample()
    change(full)
    assert.throws(() => parseProof(ended(), selected))
  }
})

test('with a loop no claim says that the function returns', () => {
  const turns = (text: string) => text.replace(' trap,', ' trap at any turn of a loop or depth of a call,')
  const partial = (text: string) => text.replace('returns and ', '') + ' whenever it returns'
  for (const [first, second, known] of [[true, true, true], [true, false, false], [false, true, false]]) {
    const {ended, selected, full} = sample()
    const asked = full.verdicts.functions[0].asked
    if (first) asked[0].text = turns(asked[0].text)
    if (second) asked[1].text = partial(asked[1].text)
    if (known) assert.deepEqual(parseProof(ended(), selected).theorems, ['safe_pair', 'post_pair'])
    else assert.throws(() => parseProof(ended(), selected))
  }
})

test('a failed companion can only keep the separately checked claims', () => {
  const {ended, selected, full} = sample()
  const row = full.verdicts.functions[0]
  row.verdict = 'partial'
  row.asked.push({text: 'result agrees with Spec.pair (AnTT SHA-256 ' + 'a'.repeat(64) + ')', verdict: 'open'})
  const details = full.definitions['words.pair']
  Object.assign(details, {claims: {embedded: details.claims, path: 'embedded', specification: 'open'}})
  const parsed = parseProof(ended(1), selected, {spec: 'Spec.antt'})
  assert.equal(parsed.embedded, true)
  assert.equal(parsed.row.verdict, 'partial')
  assert.throws(() => parseProof(ended(0), selected, {spec: 'Spec.antt'}))
  assert.throws(() => parseProof(ended(1), selected))
})

test('the editor and Box require the same complete kernel answers', () => {
  const {lines, claims, reject} = JSON.parse(fs.readFileSync(path.join(here, 'tests/reports/kernel-cases.json'), 'utf8'))
  const log = lines.join('\n') + '\n'
  checkLog(log, claims)
  for (const [old, replacement] of reject) {
    assert.ok(log.includes(old))
    assert.throws(() => checkLog(log.replace(old, replacement), claims), old)
  }
  assert.throws(() => checkLog(log, []))
  assert.throws(() => checkLog(log, claims.slice(0, 1)))
  assert.throws(() => checkLog(log, [claims[0], claims[0]]))
  assert.throws(() => checkLog(log.replaceAll('post_pair', 'safe_pair'), claims))
  ;[lines[2], lines[3]] = [lines[3], lines[2]]
  assert.throws(() => checkLog(lines.join('\n') + '\n', claims))
})

test('replay repeats the exact selection and the separate C++ and theorem inputs', () => {
  const {selected} = sample()
  const spec = {spec: '/x y/S.antt', proof: '/p.antt', cpp: {file: '/path to/helper.cpp', symbol: 'FK::under'}}
  const end = ['--only', 'words.pair', '--json', '--spec', '/x y/S.antt', '--proof', '/p.antt', '--lox', '/path to/helper.cpp', '--cpp-symbol', 'FK::under']
  assert.deepEqual(argumentsFor(selected, '/output', false, spec), ['antt', 'build', '/a package', '--out', '/output', ...end])
  assert.deepEqual(argumentsFor(selected, '/output', true, spec), ['antt', 'verify', '/a package', '/output', ...end])
  assert.throws(() => argumentsFor({...selected, id: '../wrong'}, '/output', false))
})
