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
