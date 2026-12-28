// What `rox check --json` and `rox functions` print. rox/src/report.rs writes the first.
import type {FunctionList, Found} from './core/types.ts'

export interface Outline extends FunctionList {
  folder: string
  file: string
  files: string[]
}

export interface Reason {line: number, message: string, goal?: string}
export interface RuleVerdict {line: number, text: string, proved: 'yes' | 'no' | 'unknown' | 'not asked' | 'callers', tested?: {held: number | null, broken: string | null}}

/** What a person approves: the signature, the rules, and the fields of the types that they lead to. */
export interface Promised {
  digest: string
  signature: string
  rules: string[]
  types: Record<string, Record<string, string>>
}

export interface FunctionVerdict {
  file: string
  name: string
  id: string
  line: number
  end_line: number
  safe: 'yes' | 'yes, if' | 'no' | 'unknown'
  panics: 'never' | 'only when its rule says' | 'may' | 'unknown'
  ends: 'yes' | 'no' | 'unknown' | 'not asked'
  reasons: Reason[]
  rules: RuleVerdict[]
  promise: Promised | null
  assumes_type_parameters?: boolean
  example?: {call: string, message: string, file?: string, line?: number} | null
}

export interface Report {
  format: 'rox-check-1'
  target?: string
  features?: string[]
  verification?: {
    rattle: string
    prover_sha256: string
    fresh: boolean
    cache_hits: number
    prover_batches: number
    ends: boolean
    examples: boolean
    build_scripts: boolean
    selected_file?: string
  }
  sources: Record<string, string>
  functions: FunctionVerdict[]
  refused: {file: string, line: number, message: string}[]
  verdicts_error?: string
  notes: string[]
  /** What Rox took to be right without a proof. */
  aside?: {file: string, id: string, line?: number, crate?: string}[]
}

/** A function in the editor, with what a person can approve. */
export interface Judged extends Found {promise: Promised | null}
