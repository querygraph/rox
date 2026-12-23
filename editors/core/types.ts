// What an adapter gives the core, and what the core gives it. COMMON.md says what each part means.
import type {ExtensionContext, OutputChannel, window} from 'vscode'

export type Verdict = 'proved' | 'partial' | 'refuted' | 'open' | 'unknown'

/** 'none' without a rule. 'unknown' if there is an approval and the rule couldn't be read. */
export type Standing = 'none' | 'new' | 'approved' | 'changed' | 'removed' | 'unknown'

/** Lines count from 1. */
export type Position = [line: number, column: number]
/** A whole line, or a span with columns in bytes. */
export type Spot = {line: number, span?: undefined} | {line?: number, span: [Position, Position]}
export type Place = {file: string} & Spot

/** A row of the results view, without VS Code's types. `run` is a command without its prefix. */
export interface Row {
  label: string
  icon?: string
  detail?: string
  tooltip?: string
  place?: Place
  run?: string
  arguments?: unknown[]
  children?: Row[]
  open?: boolean
}

export interface Problem {
  message: string
  place: Place
  severe: boolean
  code?: string
}

/** The functions of one version of a file, with offsets in bytes. `proof: false` says that nothing was proved. */
export interface FunctionList {
  proof: false
  source: string
  functions: {id?: string, name: string, shown?: string, bytes: [number, number], nameBytes: [number, number]}[]
}

/** The exact bytes that a check is about. */
export interface Snapshot {
  directory: string
  file: string
  files: Record<string, Buffer>
  watched: Set<string>
  dirty: boolean
}

export interface Found {
  verdict: Verdict
  sentence: string
  place?: Place
  rows?: Row[]
  facts?: unknown
}

export interface Result<F extends Found = Found> {
  functions: Record<string, F>
  problems: Problem[]
  rows: Row[]
}

/** What a person reads and approves. The digest decides. */
export interface Rule {
  digest: string
  title: string
  rows: Row[]
  contract?: unknown
}

export interface Approval {
  digest: string
  contract?: unknown
  sources: Record<string, string>
}

/** The file that a project can commit, so that a build can hold the code to what was approved. */
export interface ApprovedRules {
  format: 'approved-rules-1'
  tool: string
  rules: {file: string, function: string, digest: string, contract?: unknown}[]
}

/** The extension's settings without their prefix, and three folders. */
export interface Options {
  cwd: string
  storage: string
  extension: string
  executable?: string
  codeLens?: boolean
  [setting: string]: unknown
}

export interface Question {
  snapshot: Snapshot
  id: string
  options: Options
  signal: AbortSignal
  progress: (message: string) => void
}

/** What an adapter's own commands can use. They can drop a result, and never change it. */
export interface Tools<F extends Found = Found> {
  context: ExtensionContext
  reset: (reason?: string) => void
  // Each command says what it takes. VS Code hands over whatever its caller gave.
  register: <A extends any[]>(key: string, run: (...args: A) => unknown) => void
  options: () => Options
  log: OutputChannel
  window: typeof window
  current: () => {id: string, result: Result<F>, snapshot: Snapshot} | undefined
}

/** One language. `L` is its function list, `R` is what its tool reports, and `F` is what `read` says of each function. */
export interface Adapter<L extends FunctionList = FunctionList, R = unknown, F extends Found = Found> {
  id: string
  name: string
  extension: string
  outline(ask: {file: string, text: string, options: Options, signal: AbortSignal}): L | Promise<L>
  capture(ask: {file: string, outline: L}): Files | Promise<Files>
  check(ask: Question): Promise<R>
  read(report: R, snapshot: Snapshot, id: string): Result<F>
  /** `undefined` says that there is no rule, and `null` that it couldn't be read. */
  rule?(result: Result<F>, id: string): Rule | null | undefined
  commands?(tools: Tools<F>): void
  /** Makes the tools ready to use, and says what is there. An error says what is missing. */
  setup?(ask: {options: Options, signal: AbortSignal, progress: (message: string) => void}): Promise<Row[]>
  /** A file in the extension, to try things on. The person gets a copy. */
  example?: string
  affectsOutline?(filename: string): boolean
  agrees?(snapshot: Snapshot, outline: L): boolean
  dispose?(): void
}

/** The files of a snapshot. Those in `optional` may be missing. */
export interface Files {
  directory: string
  file: string
  names: string[]
  optional?: string[]
}

/** An error can carry problems to show at their places. */
export type Failure = Error & {code?: string, problems?: Problem[]}
