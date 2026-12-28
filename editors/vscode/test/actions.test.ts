import assert from 'node:assert/strict'
import test from 'node:test'
import {actions} from '../actions.ts'

test('the action picker follows the current language and only lists contributions in this build', () => {
  const commands = ['rox.verifyFunction', 'box.verifyFunction', 'vox.verifyFunction', 'vox.openProof', 'rox.verifyRattle',
    'rox.reviewCurrent', 'rat.check', 'rox.compareReports', 'other.verifyFunction'].map(command => ({command, title: command}))
  const list = (file: string) => actions(file, commands).flatMap(group => group.choices.map(choice => choice.command))
  const common = ['rat.check', 'rox.compareReports']
  assert.deepEqual(list('main.rs'), ['rox.verifyFunction', 'rox.reviewCurrent', ...common])
  assert.deepEqual(list('example.ml'), ['vox.verifyFunction', 'vox.openProof', ...common])
  assert.deepEqual(list('pages.blood'), ['box.verifyFunction', ...common])
  assert.deepEqual(list('lib.rt'), ['rox.verifyRattle', ...common])
  assert.deepEqual(list(''), common)
  assert.deepEqual(actions('example.ml', commands.slice(0, 1)), [])
})

test('C++ and Blood offer their own proof commands and a common way to inspect saved evidence', () => {
  const cpp = ['lux.verifyFunction', 'lux.openProof', 'lux.reviewRule', 'lux.reviewCurrent', 'lux.replayProof', 'lux.saveReport']
  const blood = ['box.verifyFunction', 'box.proveContract', 'box.proveWithSpec', 'box.proveWithLux', 'box.replayProof', 'box.openProof', 'box.saveReport']
  const shared = ['rox.reviewReport', 'rox.compareReports', 'lux.openExample', 'box.openProofExample', 'lux.checkSetup']
  const commands = [...cpp, ...blood, ...shared].map(command => ({command, title: command}))
  const listed = (name: string) => actions(name, commands).flatMap(g => g.choices.map(c => c.command))
  for (const suffix of ['cpp', 'cc', 'cxx', 'C', 'hh', 'hpp', 'hxx', 'h']) assert.deepEqual(listed('words.' + suffix), [...cpp, ...shared])
  assert.deepEqual(listed('words.c'), shared)
  assert.deepEqual(listed('words.blood'), [...blood, ...shared])
  assert.deepEqual(actions('words.cpp', commands.filter(c => !c.command.startsWith('lux.')))[0].name, 'Saved evidence')
})
