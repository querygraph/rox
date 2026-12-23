'use strict'

// Try the built VSIX, and the core with a toy language, in a real VS Code. `toy` or `rox` runs only that one.
const path = require('node:path')
const {main, packaged} = require('../../core/dev/try')

const vsix = path.join(__dirname, `../../../_build/rox-${require('../package.json').version}-${process.platform}-${process.arch}.vsix`)
main({rox: packaged(vsix, path.join(__dirname, 'host.js'))})
