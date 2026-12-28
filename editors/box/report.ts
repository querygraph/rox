// What `box check --json` and `box functions` print. box/src/check.rs writes the first, and box/src/cli.rs the second.
import type {FunctionList, Found, Verdict} from './core/types.ts'

export interface Outline extends FunctionList {
  format: 'box-functions-1'
  /** The folder of the package that the file belongs to. */
  folder: string
  /** The file, from that folder, with `/`. */
  file: string
  files: string[]
}

/** What a person approves: the function's head, and each `requires` and `ensures`. */
export interface Promised {
  digest: string
  signature: string
  rules: string[]
}

/** A function in a report of the form `verdicts-1`. COMMON.md in grotto says what each part means. */
export interface FunctionVerdict {
  file: string
  function: string
  line: number
  verdict: Verdict
  given: string[]
  asked: {text: string, verdict: Verdict}[]
  why: {cause: string, message: string, file: string, line: number}[]
}

export interface Report {
  format: 'box-check-1'
  /** What `blood --version` said, if it said it. */
  blood: string | null
  /** The SHA-256 of each Blood file of the package, tests too, by its path from the package's folder. */
  sources: Record<string, string>
  /** What went wrong, if Blood refused the package or gave no answer. */
  said: string | null
  verdicts: {format: 'verdicts-1', tool: string, unit?: string, functions: FunctionVerdict[]}
  /** One for each function of `verdicts`, in the same order. `stops` has which of its reasons, counted from 0, name a check that stays in the program. */
  functions: {file: string, function: string, sentence: string, promise: Promised | null, stops: number[],
    checks?: {proved: number, remaining: number} | null}[]
  /** How each approved contract stands, if Box was given a file of them. The editor gives none: it keeps the approvals itself. */
  approvals: {file: string, function: string, standing: string}[]
}

/** A function in the editor, with what a person can approve. */
export interface Judged extends Found {promise: Promised | null}
