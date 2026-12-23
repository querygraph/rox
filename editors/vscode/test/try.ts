// Try the built VSIX, and the core with a toy language, in a real VS Code. `toy` or `rox` runs only that one.
import fs from 'node:fs'
import path from 'node:path'
import {main, packaged} from '../../core/dev/try.ts'

const here = import.meta.dirname
const {version} = JSON.parse(fs.readFileSync(path.join(here, '../package.json'), 'utf8'))
const vsix = path.join(here, `../../../_build/rox-${version}-${process.platform}-${process.arch}.vsix`)
await main({rox: packaged(vsix, here)})
