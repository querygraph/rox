"""Try the built VSIX, and the core with a toy language, in a real VS Code. Set CODE for another VS Code.

Each has its own profile, which is thrown away, so the two run at the same time. `toy` or `rox` runs only that one.
"""
import json, os, pathlib, plistlib, shutil, subprocess, sys, tempfile, zipfile
from concurrent.futures import ThreadPoolExecutor

here = pathlib.Path(__file__).resolve().parent
core = here.parent / 'core'
app = pathlib.Path('/Applications/Visual Studio Code.app/Contents')
code = os.environ.get('CODE') or app / 'MacOS' / plistlib.loads((app / 'Info.plist').read_bytes())['CFBundleExecutable']


def rox(target):
    version = json.loads((here / 'package.json').read_text())['version']
    with zipfile.ZipFile(here.parent.parent / f'_build/rox-{version}.vsix') as archive:
        for entry in archive.infolist():
            os.chmod(archive.extract(entry, target.parent), entry.external_attr >> 16)
    return here / 'test/host.js'


def toy(target):
    shutil.copytree(core, target / 'core', ignore=shutil.ignore_patterns('test'))
    shutil.copy(core / 'test/toy/adapter.js', target)
    (target / 'extension.js').write_text("const adapter = require('./adapter')\n"
                                         "module.exports = {activate: context => require('./core/editor').install(context, adapter)}\n")
    (target / 'package.json').write_text(subprocess.run(
        ['node', '-p', "JSON.stringify(require('./manifest').manifest(require('./test/toy/manifest.json')))"],
        cwd=core, check=True, capture_output=True, text=True).stdout)
    # The tests share the adapter's module, so they look for it in the extension.
    return core / 'test/toy/host.js'


def attempt(make):
    with tempfile.TemporaryDirectory(prefix='Rox editor ') as folder:
        profile = pathlib.Path(folder).resolve()
        workspace, settings, target = profile / 'A project', profile / 'user/User/settings.json', profile / 'extension'
        for each in (workspace, settings.parent, target):
            each.mkdir(parents=True)
        tests = make(target)
        # Otherwise it downloads an update into the cache that the person's own VS Code uses.
        settings.write_text(json.dumps({'update.mode': 'none', 'extensions.autoCheckUpdates': False}))
        done = subprocess.run([code, f'--user-data-dir={profile}/user', f'--extensions-dir={profile}/extensions', '--disable-extensions',
                               '--disable-workspace-trust', '--disable-gpu', '--skip-welcome', '--skip-release-notes', '--disable-telemetry',
                               f'--extensionDevelopmentPath={target}', f'--extensionTestsPath={tests}', workspace],
                              timeout=400, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
        works = done.returncode == 0 and (workspace / 'success').exists()
        return make.__name__, works, '' if works else done.stdout[-3500:]


chosen = [f for f in (toy, rox) if f.__name__ in sys.argv[1:] or not sys.argv[1:]]
with ThreadPoolExecutor() as pool:
    results = list(pool.map(attempt, chosen))
for name, works, log in results:
    print(f'{name}: ' + ('works in VS Code.' if works else 'FAILED\n' + log))
sys.exit(not all(works for _, works, _ in results))
