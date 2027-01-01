# Box with AnTT

Ask what an ordinary Blood function returns, for every input its caller
is allowed to supply. Box checks Blood code, translates a small pure subset
and produces terms for both AnTT kernels. It can also check that a Blood
and C++ helper agree. The application stays ordinary Blood.

The existing Box connector in Rox reports the bounds and arithmetic sites
that Blood's prover lists. Its portable tool name is `box`. This companion
uses `box-antt` and declares each question separately. A site count never
enters a function proof. `rox work` and `rox compare` already understand
both streams of `verdicts-1` and full `box-check-1` and `box-antt-1` reports.
Keep the same tool and report format for both sides of a comparison.
The Box executable includes this companion. Use `box antt` wherever
these source examples use `"$bx"`. In the CLI archive, run from `antt/`
and skip the Cargo build.

[Why Box](../WHY-BOX.md) is the short case for all of this, with the
[search example](examples/search/search.blood): three checks that Blood
leaves in a program, of which Box proves two needless and breaks the third.

## See the difference

You need Blood 0.0.25, 0.0.26, 0.0.28 or 0.0.29 (`BOX_BLOOD` takes precedence over `BLOOD` and
then `blood` on PATH), the pinned Rust toolchain for source builds,
Docker with a local Unix socket, and the
[portable Vox AnTT image](https://github.com/querygraph/vox/releases/download/v0.7.0/vox-antt-linux-amd64.tar.gz)
loaded or named in `BOX_ANTT_ARCHIVE`. Box verifies the archive’s SHA-256
before loading it when the default tag is absent. The checker uses
`vox-antt:3dd03629a8f8903a0cfb`.
An alternate local tag can be given in `BOX_ANTT_IMAGE`. The layer,
configuration, architecture and the two executable hashes must match
[src/tools.rs](src/tools.rs). The command never pulls an image. Each
proof runs in a new container, with networking off, a read-only root,
private temporary storage and no host mounts. Only the generated AnTT
project goes to the checker.

Run from this folder.

```sh
cargo build --locked --release
bx="$PWD/target/release/box-antt"
out=$(mktemp -d)
"$bx" build examples/words --only pair --out "$out/good"
"$bx" verify examples/words "$out/good" --only pair
rox work "$out/good/verdicts.json"
```

The [example](examples/words/words.blood) packs two unsigned coordinates.

```blood
pub fn pair(a: u32, b: u32) -> u64
    ensures { key => (key >> 32) == a.to_u64() && (key & 0xffff_ffff) == b.to_u64() }
{
    (a.to_u64() << 32) | b.to_u64()
}
```

Now change the packing shift in a copy. The two commands marked below
must each return 1.

```sh
cp -R examples/words "$out/words"
sed 's/<< 32/<< 31/' examples/words/words.blood > "$out/words/words.blood"
"$bx" build "$out/words" --only pair --out "$out/bad"  # 1
rox work "$out/bad/verdicts.json"
rox compare "$out/good/verdicts.json" "$out/bad/verdicts.json"  # 1
```

Blood can discharge both shift bounds in either version. With the bad
shift, `pair(1, 0)` yields a pattern whose top word is zero. The exit
contract traps. AnTT checks the concrete counterexample, and Rox retains
the question about safe primitive operations and reopens the result
guarantee. Rox counts the lost question and the lost whole-function
verdict separately. [The live test](tests/live.rs) reads the actual witness
from the report and runs it through the Blood VM on both versions.

## Check a shift supplied by the caller

`words.one_hot` shifts a single bit left by `n` places. Its postcondition
shifts the result right by the same amount and requires the value 1.

```sh
"$bx" check examples/words --only one_hot
```

Change `requires n < 8` to `requires n <= 8` in a copy. At `n = 8` an
eight-bit shift traps. The [live test](tests/live.rs) checks the witness
with both kernels and reproduces `shift_out_of_bounds` in the Blood VM.
A branch that skips the shift for out-of-range counts can also prove safe.

## A lesson about one contract

In the [ring example](examples/ring/ring.blood), `next` gives the place after `i`
in a ring. Box proves that the result is a place of the ring. Change
`i + 1 < size` to `i + 1 <= size`, and it answers with a ring of one place:
`next(i = 0, size = 1)`. The Blood VM stops there too, at the `ensures`. Box
cannot read `reserved`, says so and proves nothing about it.

```sh
"$bx" check examples/ring --only next --only reserved
```

## Follow a call and a constant

The [calls example](examples/calls/calls.blood) has functions that use a
constant, call each other, return early and assign to a local.

```sh
"$bx" check examples/calls --only step --only slot
```

`step` returns early for zero because `less` requires a positive number.
Delete that line in a copy and Box refutes the safety of `step` at `n = 0`,
while `less` stays proved. Blood's VM reports the broken `requires` for the
same input. Change `SLOTS` and `slot` still proves, but `rox compare` reports
the old promise as lost, because the contract now means something else.

## Use structs, enums and `match`

The [shapes example](examples/shapes/shapes.blood) takes and returns
structs, tuples and enums.

```sh
"$bx" check examples/shapes --only largest --only Row.used --only Table.room
```

In a copy, let `largest` return the smaller part of an application. Box
refutes the contract with a value of the enum, such as `n = .App` with
`n.App.0` and `n.App.1`, and Blood's VM reports the same broken `ensures`.
`Table` has a field that Box can't read. `Table.room` never reads it
either, so the theorem doesn't mention it.

## Read from a slice or a `Vec`

In the [tables example](examples/tables/tables.blood) rows name each other by
number, so each read needs a bound.

```sh
"$bx" check examples/tables --only Store.first --only Store.size --only Store.last
```

Delete the early return of `Store.size` in a copy. Box refutes its safety
with `s.rows.len() = 0`, and Blood's VM stops at the same read. A wrong
part in `Store.first` gives a counterexample with the element itself, such
as `s.rows[0].node = .Leaf`.

## Change a parameter, or fail

In the [effects example](examples/effects/effects.blood) a meter gives out room
and can fail. The change that it makes before a failure stays.

```sh
"$bx" check examples/effects --only Meter.take --only Meter.pair --only Tank.fill
```

In a copy, delete the check that fails with `.Full`. Box refutes the claim with
the values of the meter and the size, and Blood's VM stops at the same input.

## Prove a loop

The [turns example](examples/turns/turns.blood) searches and counts in a slice,
skips spaces and climbs in steps. `digit` calls itself.

```sh
"$bx" check examples/turns --only find --only count --only Cursor.skip
```

`count` can't overflow because it stays at or below the number of turns. Box
finds that by itself and prints it. In a copy, let `Cursor.skip` look at
`c.at <= text.len()`. Its claims are then `open`, and Blood's VM stops at the
read.

## See what Box can read

```sh
"$bx" coverage "$BLEAN"
```

This lists every function of a package that has a model, and counts what
stops Box at the others. It starts no kernel and proves nothing. With
`--json` it names each function.

## Find the `requires` that a proof needs

```sh
"$bx" requires "$BLEAN" --only blean.kernel.closure
```

A function such as `k.vals[v.to_u64()]` traps unless its caller keeps `v`
in bounds. This command proposes that condition as a `requires`, in the
names of the parameters, and leaves out what the proof can do without.
A condition holds only for the path that needs it, as in
`i >= 4 || i < r.ids.len()`. Callers get what their callees need, in
their own words. Without `--only` it takes the whole package.

Of the result of a function with a loop Box knows only the contract. So this
command also proposes an `ensures` for such a function, if it has none and
Box can prove that the result is a valid index or at most a parameter:
`ensures { r => r < s.slots.len() }`. Its callers can then rely on it.

It is a proposal. No kernel runs, Blood hasn't seen the clause, and the
author decides whether it is meant. Put it into the source, then run
`check`. A search stops at a count of proof steps, so every machine
gives the same answer. `--json` writes `box-requires-1`.

## Commands and evidence

| Command | Result |
| --- | --- |
| `model DIR --only NAME [--out NEW]` | Print the AnTT equations. Optionally write the project with proof candidates. No verdict. |
| `coverage DIR [--json]` | Say which functions Box can read, and why not the others. No verdict. |
| `requires DIR [--only NAME] [--json]` | Propose a `requires` for functions that Box can only prove with one. No verdict. |
| `check DIR --only NAME [--json]` | Type-check Blood and check the generated terms with both kernels. |
| `verdicts DIR --only NAME` | Print a portable `verdicts-1` report for review. |
| `build DIR --only NAME --out NEW` | Keep the exact project, compiler definition, source hashes, kernel log, report and file inventory in a new folder. |
| `verify DIR SAVED --only NAME` | Independently extract and prove again, then compare files and tool identities. Repeat all options that identify inputs. |

Repeat `--only` for several functions. A short name means a member of
the package namespace. Use the complete name for nested namespaces.
These are selected-function verdicts. Unselected declarations have no
verdict here. A compiler error, missing name or changed source prevents
the report. Unsupported selected definitions are named as unknown.
`--timeout N` sets the time limit in seconds per compiler and kernel
invocation.

Exit 0 means the requested action succeeded. For a checking command
every requested claim passed. Exit 1 means at least one claim is open
or refuted. Exit 2 means the command lacks an answer or evidence is
stale. A missing proof is never evidence of a counterexample. Keep exit
status together with the report, including in a CI pipeline.

For the previous build, inspect `$out/good/words.pair/`.

| File | What it establishes |
| --- | --- |
| `definition.json` | The checked Blood binding, its compiler hash and the source read back by `blood show`. |
| `src/Word.antt` and `src/Code.antt` | The primitive semantics and the executable translation. |
| `src/Goals.antt` | The precise type asked of each theorem. |
| `src/Lib.antt` | The generated proof terms. |
| `kernels.log` | The kernel replay including the exact theorem names, types and trust reports. |

The parent `report.json` includes file digests and compiler and checker
identities. `verdicts.json` is for review. Neither JSON file is a proof.
`verify` constructs fresh files without executing the saved project.
Any difference, including edits to a proof, fails comparison.

### Keep a history of checks

On `build` or `verify`, `--record NEW_DIR` saves a private record in a
new directory separate from the evidence. Use one directory per run.

```sh
"$bx" build examples/words --only pair --out "$out/pair" --record "$out/first"
"$bx" verify examples/words "$out/pair" --only pair --record "$out/second"
cmp "$out/first/lineage.json" "$out/second/lineage.json"
```

- `lineage.json` binds the selected names, every visible Blood file,
  the Box executable, the invoked Blood program and check identities,
  checker pins, raw caller answers and the complete evidence inventory.
  When Blood checks locked dependencies alongside the root, the
  `blood` object also gives `checked_packages` and `package_lock_sha256`.
  Changing even whitespace in the lock changes the evidence binding.
  With a launcher, retain its image and the actual compiler digest
  separately. Keep an independent package manifest for non-Blood files.
- Each question has a role, ordered assumptions, text and verdict.
  `statement_sha256` identifies that question and its premises.
  `evidence_sha256` also covers the input binding, verdict and claim
  record. A change in an unselected file can leave the question and
  verdict identical while changing the evidence identity. Never transfer
  a proof on the strength of matching text or verdicts.
- Both kernel outcomes refer to the theorem in the record. For a
  refutation they refer to checking the counterexample. An open goal
  with no certificate has `not_run` for each kernel. An unread definition
  has a reason and no questions. A postcondition on return makes no
  termination claim.
- A readable definition's `model.clauses` keeps each `requires` and
  `ensures` in source order. A requirement is an assumption at entry.
  Its caller discharge stays unresolved. A result clause points back
  to the joint postcondition in `group`, including the role, verdict
  and both digests. Count that question once. A `proved_together`
  clause has exactly the scope of its group, including any condition
  on returning.
- At a safe return that refutes the postcondition, the first false
  clause is `false_at_witness`. Previous clauses are `held_at_witness`
  and later clauses are `not_reached_at_witness`. None of these is an
  independent theorem. A trap can refute a joint claim without
  identifying a false clause. Such clauses remain `unresolved`, as
  do clauses in open questions. A missing question gives `not_checked`.
- `clause_sha256` hashes a compact JSON object with keys in alphabetical
  order. It includes the qualified `function`, `role`, zero-based `index`
  within that role, zero-based `source_index` among all contract clauses
  and normalized `text`. Identical repeated clauses have distinct
  identities. A matching clause still needs its own evidence binding.
- `callers/` retains the raw answers to the direct caller queries Box
  used. Blood locates caller declarations. A reference gives no exact
  call site or evidence that the caller met a precondition.
- `timing.json` links the record and the private command details in
  `invocation.json` by SHA-256. Monotonic wall times cover setup through
  evidence save or comparison. Each definition's interval contains
  `operations` for model construction, writing the project and any
  kernel replay attempts, including fallbacks. Their integer offsets
  use the same origin as the parent spans. These operations account
  for part of the parent time. The earlier read phase can also search
  for invariants. A replay operation times the whole batch, including
  image checks, AnTT and both kernels. It records the resolved image,
  goal names, byte length of `src/Lib.antt` and operation status.
  Treat the claim and kernel records as the proof results. Output paths,
  arguments and caller details may be sensitive. No clock data enters
  replay evidence.

A fresh build or a matching replay can still have an open or refuted
question. Check the verdicts and exit code. A failed comparison leaves
no new record. These local files support review. Use `verify` to check
the saved evidence again.

## Existing code without a postcondition

Box can take an independent specification and an optional proof. The
specification defines `Spec.NAME` with the argument order of the Blood
function. Without `--proof`, Box tries definitional equality. With it, Box
requires `Proof.proof_NAME` at the generated `Goals.Goal_exact_NAME` type.
Supply only trusted source projects and review specifications as part
of the program. A theorem only means what the specification says.

The [BLean examples](examples/blean) need the Blood 0.0.25 BLean source
tree. `BLEAN` below is that package directory. No edits to BLean are
needed.

```sh
"$bx" check "$BLEAN" --only blean.kernel.pair \
    --spec examples/blean/Pair.antt --proof examples/blean/Proof.antt
"$bx" check "$BLEAN" --only blean.kernel.tag_of --spec examples/blean/Tag.antt
```

The first establishes which argument occupies which half of a key. The
second keeps exactly the top four bits of the header, in the top four
positions of the 32-bit result. The mathematical product stores the low
half first. A rejected companion proof is reported separately. Box checks
the embedded claims again in a clean project before retaining them.

## One theorem across Blood and C++

Set `LOX` to the Lox executable, `FTLC` to the compiler used by PluPlu
and `PLUPLU` to the PluPlu source directory. Lox must be able to use
libclang. The [bridge](examples/bridge) identifies the inputs and results
bit by bit.

```sh
"$bx" build "$BLEAN" --only blean.kernel.pair \
    --lox "$PLUPLU/src/fast_tc.cpp" --cpp-symbol FK::under \
    --spec examples/bridge/Spec.antt --proof examples/bridge/Proof.antt \
    --out "$out/joint"
```

Lox preprocesses and checks the C++ unit with FTLC and extracts the
selected definition. Box keeps its model and word library intact apart
from the module import. `CppWord.Bit` and `Word.Bit` stay separate. The
companion defines the conversions between them. Two one-bit case proofs
lift through the pairs of halves to a path between the two results.
Both kernels must accept the one theorem. The replay must include the
selected C++ function. Box repeats extraction to catch changes in an
included header. The two programs never link together.

If the two functions differ, Box first looks for an input that shows it.
It evaluates both models at zero, one, the largest word, single bits and
a fixed list of other values, within the `requires` of the function. An
input that it finds becomes a theorem: both results at that input, that
they are different words, and that the Blood function returns there. Once both kernels accept it, the equality
is `refuted`, and the report has the input with both results. Change
`<< 32` to `<< 31` in `under.cpp` alone to see it at `a = 1, b = 0`. The
claims about the Blood function stay proved. Without such an input the
authored proof is tried, and a refused proof leaves the equality `open`.
The search is a help and no part of the trusted base.

The equality is about the values of the two models, and the model of a
function has a value even where Blood traps. Read it with the safety
claim beside it. What Lox takes for granted about its inputs, such as a
reference to a live object, is listed as an assumption with "C++:" before
it. `box claims` reads both claims itself: it calls an equality proved
only if safety is proved too.

## Scope and trust

- Select the directory containing the root `package.blood`. If Blood
  also checks dependencies, the root name must match its manifest and
  each other checked package must appear in `package.lock`. Use a compiler
  or launcher that can already resolve those dependencies. The standard
  Linux launcher copies visible Blood files for self-contained examples.
  Box selects definitions from the root's files only. A call that needs
  a definition from a dependency leaves the caller `unknown`.
- Box parses one complete compiler-selected definition and checks that
  the declaration is present in the source file. It accepts pure
  functions with Boolean and unsigned 8-, 16-, 32- and 64-bit words,
  character literals, explicit casts, comparisons, bitwise operations,
  shifts, short-circuit conditions and checked and wrapping addition,
  subtraction and multiplication. Division by zero traps. For a variable
  unsigned divisor Box first bounds the quotient by the dividend and the
  remainder by the divisor (strictly). If a claim stays open, it can also
  use `a < b` to conclude `a / b == 0` and `a % b == a`. This gives
  `a % b <= a` for every nonzero `b`. It keeps the stronger model only
  when all claims succeed. Bodies can have local bindings, assignments, branches and
  early returns. An unsigned shift count can be a literal or an expression
  no wider than the shifted word. Box checks the full count against the
  word width before accepting the shift. Numeric expressions need a known
  width. Unsupported syntax, effects, references
  and calls into another package receive no proof. Computation
  resources are bounded. A product of two variables usually exceeds them
  and stays `open`; a product by a constant has a short overflow proof.
- For a `u64` product from `mul_wide`, Box keeps the factors until
  `std.u64.div_rem_wide` with a `??` fallback. It never truncates the
  product to a word. A zero divisor selects the fallback. For a nonzero
  divisor, a zero factor gives zero, a factor equal to the divisor cancels,
  and a factor at most the divisor bounds the quotient by the other factor.
  In these cases the quotient fits. Otherwise Box allows overflow as well
  as success. A successful remainder is smaller than the divisor.
  These are assumptions about the library listed under `given`. The kernels
  check the claim for every admitted result. A wrong claim can stay open
  because the bounds allow more results than the library returns.
  Box does not yet read hand-built wide words or an update of either half.
- Box reads byte literals such as `b"hi"` as slices of `u8`. It models
  the length and indexed bytes. Slice equality still yields an arbitrary
  Boolean. A literal must contain 1 to 64 printable ASCII bytes without
  escapes, embedded quotes or dollar signs.
- `saturating_add` clamps at the maximum of `u8`, `u16`, `u32` or `u64`.
  `saturating_sub` clamps at zero for `u32` and `u64`. Box reads both
  method calls such as `a.saturating_add(b)` and library calls such as
  `std.u32.saturating_sub(a, b)`.
- For `@export("name")`, Box checks the Blood body under the same conditions
  as a plain function. The report's `given` lines assume that a C caller
  supplies correctly typed values and satisfies every `requires`. Box
  does not verify the caller or the native entry checks. Parameters can
  be Boolean or integer words or slices of integer words. The result can
  be a word or absent. A pointer at the boundary leaves the function
  `unknown`.
- `i8` to `i64` are words in two's complement, with Blood's overflow traps for
  `+`, `-`, `*` and negation, and with their sign in a counterexample.
  For `i64` multiplication by a constant, Box checks the exact interval
  of inputs that fit. Two operands in the signed 32-bit range always
  have a product that fits in `i64`. Outside that range Box checks the
  unsigned product of the magnitudes and admits magnitude 2⁶³ only for
  a negative result. Thus `std.i64.MIN * 1` succeeds and
  `std.i64.MIN * -1` traps. Signed division, remainder and shifts
  have no model yet.
- Of a SIMD vector Box knows only the type. `load_slice` and `store_slice`
  have to stay inside the slice; every other result is any value. The same
  holds for `any`, `all`, `sort` and `reverse`: the block of `any` or `all`
  has to be safe for every element, and the length stays.
- A constant or a free function of the same package is read from its own
  definition and put in its place. Box takes the name in the function's
  namespace, and Blood's list of callers has to confirm each reference.
  If a called function has a contract, the caller
  must meet its `requires`, and its `ensures` must hold, since Blood traps
  on both. Definitions that a contract mentions are listed with the
  assumptions of the claim, so a changed constant comes back for review.
- For a function with `needs { Meter }`, Box can check the caller for
  every sequence of normal replies from a package-local service. Each
  reached call gets an independent value of the declared result type,
  even for identical arguments. The caller still has to evaluate those
  arguments safely. A postcondition is checked whenever the caller returns.
  Box checks the reference to the service with Blood and checks each
  called operation's name, signature and owning service hash. The
  declaration and the separate member replies from Blood are kept in
  `definition.json`. The proof assumes no particular layer. It establishes
  neither provider safety, correct wiring nor termination.
  The service operations must take Boolean or integer words by value
  and return a word. Operations with mutable parameters or declared
  failures leave the definition `unknown`. A failing case that uses an
  arbitrary reply stays `open`. Blood can skip a function with `needs`
  in its own safety profile. That skip is independent of Box's verdict.
  `definition.json` keeps the text and the hash of each definition used.
- A function can state several `requires` and several `ensures`, in any
  order. Blood checks each kind in the order of the text and stops at the
  first clause that is false, so a later clause runs only where the earlier
  ones hold. Box reads them the same way: together they say what one clause
  says with `&&` between them. Each `requires` has a line of its own under
  `given`. The `ensures` clauses are one question. If Box refutes it at an
  input where nothing traps, the reason names the first clause that is false
  there, which is where Blood stops. A function with a loop has no such name.
- Structs, tuples, enums and `Option` stand for their parts. An enum is a
  number for its variant, with the fields of every variant beside it. A
  number beyond the last variant counts as the last, and fields of other
  variants never count in `==`, which needs a derived `Eq`. Box reads
  literals with defaults and `..old`, field assignment, methods, `match`,
  `is`, `let` with a pattern and `let .. else`. A field of any other type
  can be there as long as nothing reads it. `std.num.max` and `min` follow
  the rule that Blood documents. Generic types
  and anything that reads a string are refused. A string is
  a value without parts. The code in its `${..}` still runs, so it can trap or
  change a local. A new name hides an older one until its block ends. A
  theorem mentions only the parts of structured parameters that the function
  or its contract reads.
- A function with `mut` parameters or `fails` gives its result, or one of its
  errors, together with the last value of each `mut` parameter. In `ensures`
  such a parameter means that last value, as in Blood, and the clause
  promises nothing if the function fails. A caller keeps the changes in both
  cases. Box reads `fail`, `?` and `??`. An effect on the right side of
  `&&` or `??`, or in the condition of an arm, counts only if that part runs.
  Box refuses a `??` beside another operator.
- `let x = if ..`, `match`, `loop` and `for .. else` can leave the function,
  change a local or loop in each arm. Every arm then goes on with the code
  after the statement. The same inside a larger expression is refused.
- The result of some library operations is any value of its type: `lookup`,
  `contains`, `len`, `is_empty` and `remove` of a `Map`, `len` of a `str`,
  whether two strings or slices are equal, `load_u32_le` and `load_u64_le`,
  and a few operations of `BigInt`. Of `v[a..b]` Box knows the length but
  not the elements, and of `sort_by` and `retain` the same. The
  bounds of a slice or a load are part of the safety claim. When such an
  operation traps, and that it returns otherwise, was read from the library of
  Blood 0.0.25, and compared with those of 0.0.26, 0.0.28 and 0.0.29. No kernel checks that, so the report lists it with the
  assumptions. A counterexample could need a value that the library never
  gives, so such a claim is proved or `open`, never refuted. The keys of a
  `Map` have to be words, strings, slices of them, or types with a derived
  `Eq` and `Hash`.
- A slice or a `Vec` in a parameter is a length and a function from indexes
  to elements, also inside structs and other slices. A theorem holds for all
  such functions. Every read has to be below the length. Box assumes that a
  slice has fewer than 2^48 elements, and lists this with the assumptions of
  the claim. Two reads are related only if Box computes their indexes the
  same way. If a claim needs more than that, it stays `open`. Box reports a
  counterexample only after it has found actual elements that produce it.
- Box reads `v[i] = x`, `push`, `truncate`, `clear`, `[a, b]` and
  `Vec.filled`, also through a `mut` element or a field, and a returned
  `Vec`. As in Blood, the index runs before the new value, and a write
  outside of the length traps after it. Box doesn't ask whether there is
  enough memory.
- `for x in mut v { x = .. }` writes to the element at once, as in Blood.
  In a pattern a name in capitals compares with that constant, and any
  other name binds, also where a constant has it.
- With `@overflow(wrap)` the arithmetic of a body wraps and shift counts
  are masked. Clauses and called functions stay checked, as the VM shows.
- An array like `[u32; 5]` has its length from its type. What a `Box` or an
  atomic word holds is unknown. `Box.new(x)` runs `x`. Another thread can change an atomic word,
  so each read of one gives any value. `mul_hi` gives any value too.
- A pattern may have alternatives that bind the same names. The first one
  that fits gives the values. With a condition on the arm Box refuses it,
  since Blood then tries the next alternative.
- Box reads `while`, `loop`, and `for` over a range, a slice
  or a `Vec`. It takes a loop as one turn from any state that an invariant
  admits. Blood has no syntax for invariants, so Box guesses them: a changed
  value against its value before the loop, the bound in the condition, and a
  count against the number of turns. For example, in `while i < a.len()`
  it can try `hits <= i` for a second counter of the same unsigned type.
  If the quick guesses fall short, Box can try unchanged collection
  lengths together. For example, checking that a slice has length
  `stop - first` before the loop can justify writing `first + i` at
  each index `i < stop - first` when `first <= stop`.
  For a search with two moving ends, Box can also try `lo <= hi` together
  with `hi` staying at most its original value. These bounds can justify
  a midpoint written as `lo + (hi - lo) / 2`. A guard like `hi - lo > 1`
  needs a safe subtraction even on the last test.
  The theorem checks each invariant at the start and after a turn.
  That it then holds for any number of turns is a
  rule of Box, outside of the kernels, and the report lists it with the
  assumptions of the claim. Such claims never say that the function returns:
  the contract holds "whenever it returns". A state that breaks a turn may
  not be reachable, so it leaves the claim `open` and refutes nothing. A
  function with a loop can't be compared with a companion yet.
- A loop leaves open only the parts that it writes, such as `k.far` of a large
  `k`. Box compares the rest at the end of each turn, on every path. The
  report names the written parts. That what no turn changes stays as it was
  belongs to the same rule of Box, outside of the kernels.
- The caller of a function with a loop proves what that function needs for
  these arguments: its `requires`, its invariants and its clause. Of the
  result, and of what the function writes to its `mut` parameters, it knows
  only the `ensures`. The parts that the function doesn't write keep their
  values. Box compares them at each return, and the report names the others.
- A `requires` or an `ensures` can speak of every element of a sequence. Blood takes no closure
  there, so it calls a function whose body is
  `for x in xs { if .. { return false } } true`. Box assumes the condition for
  each element that the code reads. Who has to keep it proves it for an element at
  any index: the caller for a `requires`, the function for its `ensures`. That this covers all of them is a rule of Box, listed with the
  assumptions. The condition may not trap, and it can stand under `&&` and
  `||` but not under `!`.
- A function that calls itself, directly or not, is proved for any arguments,
  with the inner call taken by its contract. That this is sound at every depth
  is again a rule of Box, listed with the assumptions. It claims neither that
  the calls end nor that they fit the stack.
- If one diagram of a claim is too large, Box proves it on each path through
  the branches, also those of a called function. The postcondition then
  cites the theorem about safety, if that one is proved. The kernels check
  that the paths together give the whole claim.
- Entry predicates must be safe to evaluate. An unsatisfiable precondition
  earns no green verdict. For an admitted input, Box checks the selected
  branches and the safety of operations in the body and postcondition.
  The truth of the result contract is a separate question. A function
  without an `ensures` clause or companion gets only a safety question.
- A symbolic bit circuit searches for proofs with a reduced ordered
  binary decision diagram. The kernels check the generated paths against
  separately generated word equations. The decision diagram is a proof
  search aid. A falsifying assignment likewise needs a theorem that the
  corresponding Boolean goal reduces to false.
- Trust Blood's checker, Box's source reader and the model of primitive
  operations. For the optional C++ bridge also trust FTLC preprocessing,
  libclang, Lox extraction and the chosen conversion. Review each contract.
  The proof concerns the AnTT model of the source, with no accepted
  axioms or native extensions. Code generation, machine instructions,
  stack and resource exhaustion and the rest of the application remain
  outside this statement. The prover is a research preview.

## Test the checker

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
ROX=/path/to/rox cargo test --locked --release --test live -- --ignored --test-threads=1
cargo test --locked --manifest-path ../rox/Cargo.toml --test box_antt
```

The ordinary Rust tests need neither Blood nor a prover. The live tests
need the tools above. The [negative cases](tests/negative/README.md) run
through both paths. They check that a trap, a false clause or an impossible
precondition never earns a proof and that the controls still pass.

Box and Lox share
[Rats at bead6216](https://github.com/querygraph/rats/commit/bead62163c22005f31724050fd0a373268ab8383).
`rats-layout` supplies `source_bit(width, count, out, left)` and
`shift_block`. Box renders the AnTT pairs and compares their bit positions
against independent signed indexing for every shift and unsigned cast.
`rats-script` supplies `complete`. Box matches each requested theorem to its
goal exactly once, checks the two kernel summaries in order and requires
every theorem to be free of axioms and native answers. The CLI and editor
test the [same malformed logs](tests/reports/kernel-cases.json).

For a direct Rattle check, put Rat on PATH and prepare its offline
toolchain. From this directory run

```sh
cargo test --locked --test rats -- --ignored --nocapture
```

The test reads the locked Cargo Git sources, checks them against the
pinned commit and builds a temporary Rat project with the actual
[Box word generator](src/word.rs). It requires a distinct passing result
for `box_word`, `rats_layout` and `rats_script`. This check excludes the
host CLI, Blood parser, subprocesses and Docker. It does not establish
the correctness of the translation from Blood.

Run `make check` in the pinned Rats checkout to check its Rust contracts
with Rox and Rattle. The 29 Rox postconditions cover layout (16), flow
(7) and script (6). Lox uses flow for C++ control flow. The checker,
Rat packages and contract sources stay in Rats.

The Rox integration test uses two real reports from the live test. Replaying
the Rust test needs no Blood or Docker. Replaying the live test checks that
the reports still agree with the actual compiler and kernels.

`FK::under` takes a 64-bit row since PluPlu `64f43d1`, so the example
needs PluPlu `32b2e1a` or an earlier one. The test takes that commit
from the history of `PLUPLU`.
With `BLEAN`, `PLUPLU`, `FTLC` and `LOX` exported, the optional integration
test replays the joint theorem, changes the shift in a private copy of the
C++ header and requires the exact proof boundary to fail while the Blood
arithmetic guarantee survives.

```sh
cargo test --locked --release --test bridge -- --ignored --test-threads=1
```
