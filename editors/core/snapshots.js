'use strict'

const fs = require('node:fs/promises')
const path = require('node:path')

// The exact bytes that a check is about: what the editor shows, and what is saved for the rest.
// `visible(filename)` gives {text, dirty} for an open file. `optional` files may be missing.
async function capture(directory, file, names, visible, optional = []) {
  const files = {}, watched = new Set()
  let dirty = false
  for (const name of [...names, ...optional]) {
    const filename = path.join(directory, name)
    watched.add(filename)
    const open = visible(filename)
    if (open?.dirty) {
      dirty = true
      files[name] = Buffer.from(open.text)
      continue
    }
    try {
      if (!(await fs.lstat(filename)).isFile()) throw Error(name + ' isn\'t a regular file.')
      files[name] = await fs.readFile(filename)
    } catch (error) {
      if (optional.includes(name) && error.code === 'ENOENT') continue
      throw error
    }
    if (open && !files[name].equals(Buffer.from(open.text))) {
      throw Error(name + ' differs from the saved file. Reload it before checking.')
    }
  }
  return {directory, file, files, watched, dirty}
}

function same(a, b) {
  const names = Object.keys(a.files)
  return a.directory === b.directory && a.file === b.file && names.length === Object.keys(b.files).length &&
    names.every(name => b.files[name]?.equals(a.files[name]))
}

module.exports = {capture, same}
