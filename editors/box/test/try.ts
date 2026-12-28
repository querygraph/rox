// Try the built VSIX in a real VS Code, with a script in place of Blood that gives kept answers. So this needs no Blood.
// `small` is the test that an extension runs which Box shares with other tools. `box` or `small` runs only that one.
import fs from 'node:fs'
import path from 'node:path'
import {main, packaged} from '../../core/dev/try.ts'

const here = import.meta.dirname
const {version} = JSON.parse(fs.readFileSync(path.join(here, '../package.json'), 'utf8'))
const vsix = path.join(here, `../../../_build/box-${version}-${process.platform}-${process.arch}.vsix`)
// The test inside VS Code takes its package and Blood's kept answers from Box's own tests.
process.env.BOX_TESTS = path.join(here, '../../../box/tests')
await main({box: packaged(vsix, here), small: packaged(vsix, path.join(here, 'small'))})
