'use strict'

// Test an editor that uses the core, and make its VSIX.
const {execFileSync} = require('node:child_process')
const fs = require('node:fs')
const path = require('node:path')
const {manifest} = require('../manifest')
const {zip} = require('./zip')

const core = path.join(__dirname, '..')
const TYPES = {json: 'application/json', js: 'application/javascript', md: 'text/markdown', vsixmanifest: 'text/xml'}

const scripts = (folder, ending) => fs.readdirSync(folder).filter(name => name.endsWith(ending)).sort().map(name => path.join(folder, name))
const escaped = text => String(text).replace(/[&<>"]/g, c => `&#${c.charCodeAt(0)};`)

/** Write package.json from manifest.json and the core's part, and return it. */
function writeManifest(folder) {
  const made = manifest(JSON.parse(fs.readFileSync(path.join(folder, 'manifest.json'), 'utf8')))
  fs.writeFileSync(path.join(folder, 'package.json'), JSON.stringify(made, null, 2) + '\n')
  return made
}

/**
 * `folder` has the adapter, `files` maps each other name in the extension to its place, and `programs` are the names
 * of those to run. `platform` is VS Code's name for the one machine that they run on, if they don't run on all.
 */
function build({folder, files = {}, programs = [], platform, out}) {
  const made = writeManifest(folder)
  execFileSync('node', ['--test', ...scripts(path.join(core, 'test'), '.test.js'), ...scripts(path.join(folder, 'test'), '.test.js')], {cwd: folder, stdio: 'inherit'})
  const all = {...files, 'README.md': path.join(folder, 'README.md'), 'package.json': path.join(folder, 'package.json')}
  for (const place of scripts(folder, '.js').filter(p => path.basename(p) !== 'build.js')) all[path.basename(place)] = place
  for (const place of scripts(core, '.js')) all['core/' + path.basename(place)] = place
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
  const entries = Object.entries(texts).map(([name, text]) => ({name, data: Buffer.from(text)}))
  for (const name of Object.keys(all).sort()) entries.push({name: 'extension/' + name, data: fs.readFileSync(all[name]), program: programs.includes(name)})
  const target = path.join(out, `${made.name}-${made.version}${platform ? '-' + platform : ''}.vsix`)
  fs.mkdirSync(out, {recursive: true})
  fs.writeFileSync(target, zip(entries))
  return target
}

module.exports = {build, writeManifest}
