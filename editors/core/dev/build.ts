// Test an editor that uses the core, compile it, and make its VSIX.
import {execFileSync} from 'node:child_process'
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import {manifest} from '../manifest.ts'
import {checkTypes, compile} from './compile.ts'
import {zip} from './zip.ts'
import type {Entry} from './zip.ts'

const core = path.join(import.meta.dirname, '..')
const TYPES = {json: 'application/json', js: 'application/javascript', md: 'text/markdown', vsixmanifest: 'text/xml'}

const scripts = (folder: string, ending: string) => fs.readdirSync(folder).filter(name => name.endsWith(ending)).sort().map(name => path.join(folder, name))
const escaped = (text: unknown) => String(text).replace(/[&<>"]/g, c => `&#${c.charCodeAt(0)};`)

/** Write package.json from manifest.json and the core's part, and return it. */
export function writeManifest(folder: string) {
  const made = manifest(JSON.parse(fs.readFileSync(path.join(folder, 'manifest.json'), 'utf8')))
  fs.writeFileSync(path.join(folder, 'package.json'), JSON.stringify(made, null, 2) + '\n')
  return made
}

export interface Parts {
  /** Has the adapter, and a tsconfig.json that compiles extension.ts. */
  folder: string
  /** The project that checks the types of everything, with the tests and dev/. */
  types: string
  /** Each other name in the extension, and its place. */
  files?: Record<string, string>
  /** The names of those to run. */
  programs?: string[]
  /** VS Code's name for the one machine that they run on, if they don't run on all. */
  platform?: string
  out: string
}

export function build(parts: Parts) {
  checkTypes(parts.types)
  const compiled = fs.mkdtempSync(path.join(os.tmpdir(), 'compiled-'))
  try {
    compile(parts.folder, compiled)
    return pack(parts, compiled)
  } finally {
    fs.rmSync(compiled, {recursive: true, force: true})
  }
}

function pack({folder, files = {}, programs = [], platform, out}: Parts, compiled: string) {
  const made = writeManifest(folder)
  execFileSync(process.execPath, ['--test', ...scripts(path.join(core, 'test'), '.test.ts'), ...scripts(path.join(folder, 'test'), '.test.ts')], {cwd: folder, stdio: 'inherit'})
  const all: Record<string, string> = {...files, 'README.md': path.join(folder, 'README.md'), 'package.json': path.join(folder, 'package.json')}
  for (const place of scripts(compiled, '.js')) all[path.basename(place)] = place
  for (const place of scripts(path.join(compiled, 'core'), '.js')) all['core/' + path.basename(place)] = place
  const plain = Object.keys(all).filter(name => !(path.extname(name).slice(1) in TYPES))
  const texts = {
    '[Content_Types].xml': '<?xml version="1.0" encoding="utf-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">'
      + Object.entries(TYPES).map(([e, type]) => `<Default Extension="${e}" ContentType="${type}"/>`).join('')
      + plain.map(name => `<Override PartName="/extension/${escaped(name)}" ContentType="application/octet-stream"/>`).join('') + '</Types>',
    'extension.vsixmanifest': `<?xml version="1.0" encoding="utf-8"?>
<PackageManifest Version="2.0.0" xmlns="http://schemas.microsoft.com/developer/vsx-schema/2011">
<Metadata><Identity Language="en-US" Id="${escaped(made.name)}" Version="${escaped(made.version)}" Publisher="${escaped(made.publisher)}"${platform ? ` TargetPlatform="${platform}"` : ''}/>
<DisplayName>${escaped(made.displayName)}</DisplayName><Description xml:space="preserve">${escaped(made.description)}</Description>
<Categories>${made.categories.map(escaped).join(',')}</Categories>
<Properties><Property Id="Microsoft.VisualStudio.Code.Engine" Value="${escaped(made.engines.vscode)}"/>
<Property Id="Microsoft.VisualStudio.Code.ExtensionKind" Value="workspace"/></Properties></Metadata>
<Installation><InstallationTarget Id="Microsoft.VisualStudio.Code"/></Installation><Dependencies/>
<Assets><Asset Type="Microsoft.VisualStudio.Code.Manifest" Path="extension/package.json" Addressable="true"/>
<Asset Type="Microsoft.VisualStudio.Services.Content.Details" Path="extension/README.md" Addressable="true"/></Assets></PackageManifest>`}
  const entries: Entry[] = Object.entries(texts).map(([name, text]) => ({name, data: Buffer.from(text)}))
  for (const name of Object.keys(all).sort()) entries.push({name: 'extension/' + name, data: fs.readFileSync(all[name]), program: programs.includes(name)})
  const target = path.join(out, `${made.name}-${made.version}${platform ? '-' + platform : ''}.vsix`)
  fs.mkdirSync(out, {recursive: true})
  fs.writeFileSync(target, zip(entries))
  return target
}

