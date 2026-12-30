// The walkthrough, source editor, tests and film all use this one sequence.
export const steps = ['open', 'prove', 'change', 'witness', 'repair', 'replay'] as const
export type Step = typeof steps[number]
export const ids = ['rust', 'oxcaml', 'blood', 'cpp'] as const
export type Id = typeof ids[number]

export interface Lesson {
  id: Id
  language: string
  engine: string
  title: string
  file: string
  other: string[]
  claim: string
  owner: string
  kind: string
  given: string
  question: string
  edit: [string, string]
  why: string
  scope: string
  line: string
  action: string
  explain: string
}

export const lessons: Record<Id, Lesson> = {
  rust: {
    id: 'rust', language: 'Rust', engine: 'Rox · Rattle', title: 'Split a bill',
    file: 'src/lib.rs', other: ['Cargo.toml'],
    claim: 'share_safe', owner: 'rox', kind: 'safety',
    given: 'The bill in cents and the guest count fit in u32. Zero guests is allowed.',
    question: 'Can share divide by zero or cause undefined behavior?',
    edit: ['guests == 0', 'guests == 1'],
    why: 'The guard handles one guest. What happens when the table is empty?',
    scope: 'Rattle checks this Rust build for safety and panics. The proof says nothing about rounding a bill.',
    line: 'cents / guests', action: 'Change the guard to 1',
    explain: 'Rox will run the built-in Rust example with rustc to look for a panic. It only runs this exact lesson text.'
  },
  oxcaml: {
    id: 'oxcaml', language: 'OxCaml', engine: 'Vox', title: 'Price a delivery',
    file: 'postage/rate.ml', other: [],
    claim: 'quote_standard', owner: 'vox', kind: 'contract',
    given: 'The subtotal is nonnegative. All amounts are in cents.',
    question: 'Does quote charge 499 below 5000 and zero from 5000 up?',
    edit: ['subtotal < 5000', 'subtotal < 5001'],
    why: 'The price rule still promises free delivery on a $50 order. Try that boundary.',
    scope: 'Vox checks the contract on its model of the typed OxCaml function. The compiler and shared libraries are trusted.',
    line: 'if subtotal <', action: 'Raise the cutoff to 5001',
    explain: 'Vox searches its model for a failing order. The two AnTT kernels check successful proofs.'
  },
  blood: {
    id: 'blood', language: 'Blood', engine: 'Box', title: 'Wrap a ring index',
    file: 'ring/ring.blood', other: ['ring/package.blood'],
    claim: 'next_in_bounds', owner: 'box', kind: 'postcondition',
    given: 'The current position i is less than size. Both are u32.',
    question: 'Does next always return a position below size?',
    edit: ['i + 1 < size', 'i + 1 <= size'],
    why: 'The equality case walks past the last slot. How small can a failing ring be?',
    scope: 'Box proves a model of next. The translation is trusted. This is separate from Blood’s own checks.',
    line: 'if i + 1', action: 'Allow equality',
    explain: 'Box asks the two AnTT kernels to check the counterexample. The other function, reserved, is outside this claim.'
  },
  cpp: {
    id: 'cpp', language: 'C++', engine: 'Lox · Box', title: 'Pack the same key',
    file: 'bridge/under.cpp', other: ['bridge/Spec.antt', 'bridge/Proof.antt', 'words/package.blood', 'words/words.blood'],
    claim: 'pair_is_under', owner: 'box', kind: 'equality',
    given: 'Two unsigned 32-bit words. The first goes into the high half of a 64-bit key.',
    question: 'Do FK::under in C++ and words.pair in Blood produce the same key?',
    edit: ['<< 32', '<< 31'],
    why: 'Only the C++ shift moved. The independent Blood function still shifts by 32.',
    scope: 'This checks one reviewed pair of models. The translations are trusted. Standalone C++ proofs are on hold.',
    line: 'static_cast', action: 'Shift by 31',
    explain: 'Lox supplies the C++ word model. Box compares it with the Blood model. A safety proof alone cannot establish agreement.'
  }
}

export const command = (id: Id, step: Step) => 'rox.lesson.' + id + '.' + step
export const contextKey = (id: Id, step: Step) => command(id, step) + '.complete'
export const walkthrough = (id: Id) => 'roxLesson-' + id
export const sourceFiles = (l: Lesson) => ['rox.toml', l.file, ...l.other]

export function actions(l: Lesson): Record<Step, string> {
  return {
    open: 'Open ' + l.file.split('/').at(-1),
    prove: 'Prove the original',
    change: l.action,
    witness: l.id === 'rust' ? 'Check and run the example' : 'Find the counterexample',
    repair: 'Repair the edit',
    replay: 'Replay the original proof'
  }
}

export function editRange(source: string, from: string) {
  const start = source.indexOf(from)
  if (start < 0 || source.lastIndexOf(from) !== start) throw Error('The lesson needs exactly one occurrence of ' + from + '.')
  return {start, end: start + from.length}
}

export function changed(l: Lesson, original: string) {
  const {start, end} = editRange(original, l.edit[0])
  return original.slice(0, start) + l.edit[1] + original.slice(end)
}

export function guide(l: Lesson, step: Step) {
  const title: Record<Step, string> = {
    open: 'Read the question', prove: 'Prove the original', change: 'Change one condition',
    witness: 'Inspect a counterexample', repair: 'Repair without saving', replay: 'Replay the proof'
  }
  if (l.id === 'cpp') title.change = 'Move one bit'
  const text: Record<Step, string> = {
    open: 'Open a working copy beside the lesson. The original project stays untouched.',
    prove: 'Read the assumptions and check the built-in project. Rat will keep the evidence.',
    change: 'This edits the example in the editor. The original file stays on disk.',
    witness: l.explain,
    repair: 'Put the original expression back. The old result disappears when its input changes.',
    replay: 'Rat checks the saved evidence again against the text on screen.'
  }
  const note: Record<Step, string> = {
    open: l.given, prove: l.scope, change: l.why, witness: l.why,
    repair: 'Compare the changed expression with the rule. Keep the rule fixed.',
    replay: 'A replay checks the same statement again. A person still has to decide whether it is the right one.'
  }
  return {title: title[step], text: text[step], note: note[step]}
}

export function walkthroughs() {
  return ids.map(id => {
    const l = lessons[id]
    return {
      id: walkthrough(id), title: 'Rox · ' + l.language + ' · ' + l.title, description: l.question,
      steps: steps.map(step => {
        const {title, text} = guide(l, step)
        return {
          id: id + '-' + step, title,
          description: text + '\n[' + actions(l)[step] + '](command:' + command(id, step) + ')',
          media: {markdown: 'lessons/steps/' + id + '-' + step + '.md'},
          completionEvents: ['onContext:' + contextKey(id, step)]
        }
      })
    }
  })
}
