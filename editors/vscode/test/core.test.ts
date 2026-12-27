import assert from 'node:assert/strict'
import fs from 'node:fs'
import path from 'node:path'
import test from 'node:test'
import {digests} from '../dev/core.ts'

const editors = path.join(import.meta.dirname, '../..')

test('the copy of the shared core is the one that grotto has', () => {
  // Change the core in grotto, then run dev/core.ts.
  assert.deepEqual(digests(path.join(editors, 'core')), JSON.parse(fs.readFileSync(path.join(editors, 'core.json'), 'utf8')).files)
})
