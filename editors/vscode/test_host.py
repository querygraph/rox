"""Try the built VSIX in a real VS Code, with a profile that is thrown away. Set CODE for another VS Code."""
import json, os, pathlib, plistlib, subprocess, tempfile, zipfile

here = pathlib.Path(__file__).resolve().parent
app = pathlib.Path('/Applications/Visual Studio Code.app/Contents')
code = os.environ.get('CODE') or app / 'MacOS' / plistlib.loads((app / 'Info.plist').read_bytes())['CFBundleExecutable']
version = json.loads((here / 'package.json').read_text())['version']
with tempfile.TemporaryDirectory(prefix='Rox editor ') as folder:
    profile = pathlib.Path(folder).resolve()
    with zipfile.ZipFile(here.parent.parent / f'_build/rox-{version}.vsix') as archive:
        for entry in archive.infolist():
            os.chmod(archive.extract(entry, profile), entry.external_attr >> 16)
    workspace = profile / 'A project'
    workspace.mkdir()
    settings = profile / 'user/User/settings.json'
    settings.parent.mkdir(parents=True)
    # Otherwise it downloads an update into the cache that the person's own VS Code uses.
    settings.write_text(json.dumps({'update.mode': 'none', 'extensions.autoCheckUpdates': False}))
    subprocess.run([code, f'--user-data-dir={profile}/user', f'--extensions-dir={profile}/extensions', '--disable-extensions',
                    '--disable-workspace-trust', '--disable-gpu', '--skip-welcome', '--skip-release-notes', '--disable-telemetry',
                    f'--extensionDevelopmentPath={profile}/extension', f'--extensionTestsPath={here}/test/host.js', workspace],
                   check=True, timeout=400)
    if not (workspace / 'success').exists():
        raise SystemExit('The tests did not finish.')
print('The extension works in VS Code.')
