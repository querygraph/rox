// Try the built VSIX, and the core with a toy language, in a real VS Code. `toy`, `rox` or `small` runs only that one.
// `small` is the test that an extension runs which Rox shares with other tools. It needs no prover.
import fs from 'node:fs'
import path from 'node:path'
import {main, packaged} from '../../core/dev/try.ts'

const here = import.meta.dirname
const {version} = JSON.parse(fs.readFileSync(path.join(here, '../package.json'), 'utf8'))
const vsix = path.join(here, `../../../_build/rox-${version}-${process.platform}-${process.arch}.vsix`)
await main({rox: packaged(vsix, here), small: packaged(vsix, path.join(here, 'small'))})
