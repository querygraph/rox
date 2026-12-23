// Positions and digests. Tools count UTF-8 bytes, and VS Code counts UTF-16 units.
import crypto from 'node:crypto'
import type {FunctionList, Position, Spot} from './types.ts'

/** A function, with offsets into the text. */
export interface Item {id: string, name: string, shown: string, from: number, end: number, nameStart: number, nameEnd: number}

export const hash = (data: crypto.BinaryLike) => crypto.createHash('sha256').update(data).digest('hex')

// The functions of an outline, as offsets into the text that it was made from.
export function functions(text: string, data: FunctionList): Item[] {
  const bytes = Buffer.from(text)
  if (data.proof !== false || data.source !== hash(bytes)) throw Error('The function list is for another version of this file.')
  const at = (offset: number) => {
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
export function atSelection<I extends Pick<Item, 'from' | 'end'>>(items: I[], start: number, end: number) {
  const around = items.filter(f => f.from <= start && end <= f.end).sort((a, b) => b.from - a.from)
  if (around.length) return around[0]
  const touched = items.filter(f => start < f.end && end > f.from)
  return touched.length === 1 ? touched[0] : undefined
}

// Where a place starts and ends, as VS Code counts lines and columns.
export function range(text: string, place: Spot): [Position, Position] {
  const lines = text.split('\n')
  const clamp = (line: number) => Math.max(0, Math.min(lines.length - 1, line - 1))
  if (!place.span) {
    const line = clamp(place.line), content = lines[line].trimEnd()
    return [[line, content.length - content.trimStart().length], [line, content.length]]
  }
  const at = ([line, column]: Position): Position => {
    const bytes = Buffer.from(lines[clamp(line)])
    return [clamp(line), bytes.toString('utf8', 0, Math.max(0, Math.min(bytes.length, column))).length]
  }
  return [at(place.span[0]), at(place.span[1])]
}

