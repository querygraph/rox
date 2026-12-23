"""Test the editor and make a VSIX in _build/. `--manifest` only writes package.json again."""
import json, pathlib, subprocess, sys, zipfile

here = pathlib.Path(__file__).resolve().parent
root, core = here.parent.parent, here.parent / 'core'
made = subprocess.run(['node', '-p', "JSON.stringify(require('../core/manifest').manifest(require('./manifest.json')), null, 2)"],
                      cwd=here, check=True, capture_output=True, text=True).stdout
(here / 'package.json').write_text(made)
if '--manifest' in sys.argv:
    sys.exit()
subprocess.run(['node', '--test', *map(str, sorted([*core.glob('test/*.test.js'), *here.glob('test/*.test.js')]))], cwd=here, check=True)
files = {name: here / name for name in ('package.json', 'extension.js', 'adapter.js', 'README.md')}
files |= {f'core/{p.name}': p for p in core.glob('*.js')}
files |= {'tool/bin/rox': root / 'bin/rox'} | {f'tool/rox/{p.name}': p for p in [*(root / 'rox').glob('*.py'), root / 'rox/prover.json']}
package = json.loads(made)
target = root / f"_build/{package['name']}-{package['version']}.vsix"
target.parent.mkdir(exist_ok=True)
types = ''.join(f'<Default Extension="{e}" ContentType="{t}"/>' for e, t in
                {'json': 'application/json', 'js': 'application/javascript', 'md': 'text/markdown', 'py': 'text/x-python',
                 'vsixmanifest': 'text/xml'}.items())
texts = {
    '[Content_Types].xml': f'<?xml version="1.0" encoding="utf-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">{types}'
                           '<Override PartName="/extension/tool/bin/rox" ContentType="text/plain"/></Types>',
    'extension.vsixmanifest': f'''<?xml version="1.0" encoding="utf-8"?>
<PackageManifest Version="2.0.0" xmlns="http://schemas.microsoft.com/developer/vsx-schema/2011">
<Metadata><Identity Language="en-US" Id="{package['name']}" Version="{package['version']}" Publisher="{package['publisher']}"/>
<DisplayName>{package['displayName']}</DisplayName><Description xml:space="preserve">{package['description']}</Description>
<Categories>{','.join(package['categories'])}</Categories>
<Properties><Property Id="Microsoft.VisualStudio.Code.Engine" Value="{package['engines']['vscode']}"/>
<Property Id="Microsoft.VisualStudio.Code.ExtensionKind" Value="workspace"/></Properties></Metadata>
<Installation><InstallationTarget Id="Microsoft.VisualStudio.Code"/></Installation><Dependencies/>
<Assets><Asset Type="Microsoft.VisualStudio.Code.Manifest" Path="extension/package.json" Addressable="true"/>
<Asset Type="Microsoft.VisualStudio.Services.Content.Details" Path="extension/README.md" Addressable="true"/></Assets></PackageManifest>'''}
with zipfile.ZipFile(target, 'w', zipfile.ZIP_DEFLATED) as archive:
    for name, data in [*texts.items(), *((f'extension/{n}', p.read_bytes()) for n, p in sorted(files.items()))]:
        entry = zipfile.ZipInfo(name, (2026, 1, 1, 0, 0, 0))
        entry.external_attr = (0o755 if name.endswith('bin/rox') else 0o644) << 16
        entry.compress_type = zipfile.ZIP_DEFLATED
        archive.writestr(entry, data)
print(target)
