import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'

export const bloodVersion = '0.0.25'
export const preparedBlood = (home: string) => path.join(home, '.local/share/rox/blood-' + bloodVersion, 'box-blood')

// Only the machine setting can override a prepared launcher. A launcher
// retains its own local image record, even if that image needs repair.
export function bloodProgram(setting: unknown, system = process.platform + '-' + process.arch,
  home = os.homedir(), exists: (file: string) => boolean = fs.existsSync) {
  if (setting !== undefined && setting !== '') {
    if (typeof setting !== 'string' || !path.isAbsolute(setting)) throw Error('Choose an absolute path for box.blood.')
    return setting
  }
  const launcher = preparedBlood(home)
  if (system === 'darwin-x64' || exists(launcher)) return launcher
  const installed = path.join(home, '.blood/bin/blood')
  return exists(installed) ? installed : 'blood'
}
