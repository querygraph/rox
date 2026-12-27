interface Command {command: string, title: string, category?: string, icon?: string, enablement?: string}
type Menus = Record<string, {command: string, when?: string, group?: string}[]>

const FURTHER = {
  verifyFile: 'Verify Every Function in This File',
  checkSetup: 'Check Setup',
  openExample: 'Open an Example'
}

/** A tool's manifest.json. The rest of it goes into package.json as it is. */
export interface Own {
  id: string
  name: string
  extension: string
  version?: string
  publisher?: string
  displayName?: string
  description?: string
  files?: string[]
  commands?: Command[]
  menus?: Menus
  settings?: Record<string, unknown>
  /** Those of the core's further commands that the adapter has what it takes for. */
  offers?: (keyof typeof FURTHER)[]
  [more: string]: unknown
}

/** Those of an extension's settings that are one tool's, each with its name without the tool's prefix. An extension can hold several tools. */
export const settingsOf = (id: string, keys: string[]): [key: string, name: string][] =>
  keys.filter(key => key.startsWith(id + '.')).map(key => [key, key.slice(id.length + 1)])

// A tool's own menu items come after the core's, and may be in places where the core has none.
const joined = (own: Menus, core: Menus): Menus => Object.fromEntries([...new Set([...Object.keys(core), ...Object.keys(own)])]
  .map(place => [place, [...(core[place] || []), ...(own[place] || [])]]))

// The parts of package.json that every extension on this core has. `own` is a tool's manifest.json.
export function manifest(own: Own) {
  const {id, name, extension, files = [], commands = [], menus = {}, settings = {}, offers = [], ...rest} = own
  const command = (key: string, title: string, icon?: string, enablement?: string): Command => ({command: id + '.' + key, title, category: name,
    ...(icon ? {icon: '$(' + icon + ')'} : {}), ...(enablement ? {enablement: id + '.' + enablement} : {})})
  const here = 'resourceScheme == file && resourceExtname == ' + extension + ' && isWorkspaceTrusted'
  const view = 'view == ' + id + '.results && ' + id + '.'
  return {
    ...rest,
    name: id,
    engines: {vscode: '^1.93.0'},
    categories: ['Programming Languages', 'Testing'],
    extensionKind: ['workspace'],
    activationEvents: ['onStartupFinished'],
    main: './extension.js',
    capabilities: {untrustedWorkspaces: {supported: false, description: name + ' runs local compilers and proof tools.'}, virtualWorkspaces: {supported: false}},
    contributes: {
      commands: [
        command('verifyFunction', 'Verify Function', 'verified'),
        command('selectFunction', 'Select Function to Verify…', 'list-selection'),
        command('showResults', 'Show Verification Results'),
        command('showOutput', 'Show Details'),
        command('approveRule', 'Approve the Rule', 'thumbsup', 'canApprove'),
        command('forgetRule', 'Forget the Approved Rule', 'trash', 'hasRule'),
        command('exportApprovals', 'Export Approved Rules…', 'export', 'hasRule'),
        command('cancel', 'Cancel Verification', 'debug-stop', 'running'),
        ...offers.map(key => command(key, FURTHER[key])),
        ...commands],
      menus: joined(menus, {
        'editor/title': [{command: id + '.verifyFunction', when: here, group: 'navigation@55'}],
        'editor/context': [
          {command: id + '.verifyFunction', when: here, group: '1_modification@1'},
          {command: id + '.selectFunction', when: here, group: '1_modification@2'},
          ...(offers.includes('verifyFile') ? [{command: id + '.verifyFile', when: here, group: '1_modification@3'}] : [])],
        'view/title': [
          {command: id + '.cancel', when: view + 'running', group: 'navigation'},
          {command: id + '.approveRule', when: view + 'canApprove', group: 'navigation@1'}]
      }),
      views: {explorer: [{id: id + '.results', name, when: id + '.active', visibility: 'visible'}]},
      configuration: {title: name, properties: {
        [id + '.executable']: {type: 'string', scope: 'machine', default: '',
          description: 'Absolute path to a ' + id + ' executable. Leave empty to use the one in this extension.'},
        [id + '.codeLens']: {type: 'boolean', default: true,
          description: 'Show Verify links above functions. No proof starts until you ask for one.'},
        ...settings}}
    },
    files: ['extension.js', 'adapter.js', 'core', ...files, 'README.md']
  }
}

