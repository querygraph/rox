'use strict'

// Positions and digests. Tools count UTF-8 bytes, and VS Code counts UTF-16 units.
const crypto = require('node:crypto')

const hash = data => crypto.createHash('sha256').update(data).digest('hex')

// The functions of an outline, as offsets into the text that it was made from.
function functions(text, data) {
  const bytes = Buffer.from(text)
  if (data.proof !== false || data.source !== hash(bytes)) throw Error('The function list is for another version of this file.')
  const at = offset => {
    if (!Number.isSafeInteger(offset) || offset < 0 || offset > bytes.length || (bytes[offset] & 192) === 128) {
      throw Error('The function list has an invalid position.')
    }
    return bytes.toString('utf8', 0, offset).length
  }
  return data.functions.map(f => {
    const item = {id: f.id || f.name, name: f.name, shown: f.shown || f.name,
      from: at(f.bytes[0]), end: at(f.bytes[1]), nameStart: at(f.nameBytes[0]), nameEnd: at(f.nameBytes[1])}
    if (text.slice(item.nameStart, item.nameEnd) !== f.name) throw Error('The function list disagrees with the file.')
    return item
  })
}

// The innermost function around a selection, or the only one that it touches.
function atSelection(items, start, end) {
  const around = items.filter(f => f.from <= start && end <= f.end).sort((a, b) => b.from - a.from)
  if (around.length) return around[0]
  const touched = items.filter(f => start < f.end && end > f.from)
  return touched.length === 1 ? touched[0] : undefined
}

// A place is {file, line} for a whole line, or {file, span: [[line, column], [line, column]]}, with columns in bytes.
function range(text, place) {
  const lines = text.split('\n')
  const clamp = line => Math.max(0, Math.min(lines.length - 1, line - 1))
  if (!place.span) {
    const line = clamp(place.line), content = lines[line].trimEnd()
    return [[line, content.length - content.trimStart().length], [line, content.length]]
  }
  return place.span.map(([line, column]) => {
    const bytes = Buffer.from(lines[clamp(line)])
    return [clamp(line), bytes.toString('utf8', 0, Math.max(0, Math.min(bytes.length, column))).length]
  })
}

module.exports = {hash, functions, atSelection, range}
