'use strict'

// A zip file with the same bytes for the same content, on any machine.
const zlib = require('node:zlib')

const JANUARY_2026 = ((2026 - 1980) << 9 | 1 << 5 | 1) << 16

/** `entries` has a name, the content and whether it is a program, for each. */
function zip(entries) {
  const parts = [], index = []
  let at = 0
  for (const {name, data, program} of entries) {
    const path = Buffer.from(name), small = zlib.deflateRawSync(data, {level: 9})
    const about = Buffer.alloc(26)
    about.writeUInt16LE(20, 0)
    about.writeUInt16LE(0x800, 2) // names are in UTF-8
    about.writeUInt16LE(8, 4)
    about.writeUInt32LE(JANUARY_2026 >>> 0, 6)
    about.writeUInt32LE(zlib.crc32(data), 10)
    about.writeUInt32LE(small.length, 14)
    about.writeUInt32LE(data.length, 18)
    about.writeUInt16LE(path.length, 22)
    parts.push(Buffer.from('PK\x03\x04', 'latin1'), about, path, small)
    const rest = Buffer.alloc(14)
    rest.writeUInt32LE(((program ? 0o100755 : 0o100644) << 16) >>> 0, 6)
    rest.writeUInt32LE(at, 10)
    index.push(Buffer.from('PK\x01\x02\x14\x03', 'latin1'), about, rest, path)
    at += 4 + about.length + path.length + small.length
  }
  const list = Buffer.concat(index), end = Buffer.alloc(22)
  end.write('PK\x05\x06', 0, 'latin1')
  end.writeUInt16LE(entries.length, 8)
  end.writeUInt16LE(entries.length, 10)
  end.writeUInt32LE(list.length, 12)
  end.writeUInt32LE(at, 16)
  return Buffer.concat([...parts, list, end])
}

module.exports = {zip}
