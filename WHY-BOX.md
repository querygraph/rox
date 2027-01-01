# Why Box

**Blood shows you the checks that it couldn't remove. Box tells you which of them is a bug.**

If you write Blood, you have contracts beside your code, checked arithmetic and a bound on every read. The compiler proves what it can and takes those checks out. The rest stay in the program, so a wrong value never slips through quietly: the program traps.

A trap is still a crash, and it comes at the one input that no test had. Blood says so itself. Of `requires` and `ensures` its [security policy](https://github.com/anomalyco/blood/blob/6e9dfaa/.github/SECURITY.md) says: "They are not proofs."

Box asks the question that is left: *is there an input that traps, or that breaks the contract?* If there is one, Box shows it, and you can run it. If there is none, two proof checkers confirm that for every input, and not only for the ones that you tried.

You write no proofs and learn no new language. Box reads your ordinary `.blood` files, with the `requires` and `ensures` that you write anyway, and changes nothing in them.

Everything below ran on 30 December 2026 on an Intel Mac, with Blood 0.0.25 and Box `59b1a44`, the version pinned for Rox 0.3.0. The [search example](box-antt/examples/search/search.blood) is in the repository. Two [live tests](box-antt/tests/live.rs) repeat what this page says about it and about the ring. They passed with Blood 0.0.25 and 0.0.26, and later that day with 0.0.28.

## Three checks that stay

Here are two functions of the example with their contracts, and a test. The middle is written the way most of us write it first.

```blood
// The place in the middle of two places.
pub fn mid(lo: u32, hi: u32) -> u32
    requires lo <= hi
    ensures { m => lo <= m && m <= hi }
{
    (lo + hi) / 2
}

// Where `key` is in a sorted slice, or where it would go.
pub fn find(xs: [u32], key: u32) -> u64
    ensures { at => at <= xs.len() }
{
    let (lo, hi) = (0u64, xs.len())
    while lo < hi {
        let m = (lo + hi) / 2
        if xs[m] < key { lo = m + 1 } else { hi = m }
    }
    lo
}

test "small cases" {
    assert mid(2, 8) == 5
    assert find([1, 3, 5, 7], 5) == 2
}
```

`blood test` is green. `box check` asks Blood's compiler what it proved, and says it in plain words.

```console
$ box check .
  ! search.mid    Blood proved 1 of 2 checks in advance, and 1 can stop the program
      Blood didn't prove that the check of an addition at line 8, column 5 can't fail.
  ! search.find   Blood proved 2 of 4 checks in advance, and 2 can stop the program
      Blood didn't prove that the check of an addition at line 17, column 17 can't fail.
      Blood didn't prove that the check of an index at line 18, column 12 can't fail.
```

These are the lines about the two functions. Three checks stay in the program: two additions and one read. Is one of them a bug? Blood can't say, and it doesn't pretend to. It keeps the checks, and the first input that breaks one will tell you, in a test if you are lucky.

## One of them is a bug

```console
$ box antt check . --only mid --only find
search.blood:12  search.find  proved
  proved  entry is defined and admitted inputs cause no arithmetic or shift trap at any turn of a loop or depth of a call, including in the exit predicate
  proved  satisfies ensures { at => at <= xs.len() } whenever it returns
search.blood:4  search.mid  refuted
  refuted  entry is defined and admitted inputs cause no arithmetic or shift trap, including in the exit predicate
  refuted  returns and satisfies ensures { m => lo <= m && m <= hi }
  counterexample: search.mid(lo = 1, hi = 4294967295) breaks entry is defined and admitted inputs cause no arithmetic or shift trap, including in the exit predicate in the Blood model
  counterexample: search.mid(lo = 1, hi = 4294967295) breaks returns and satisfies ensures { m => lo <= m && m <= hi } in the Blood model
```

The two checks in `find` can never fire, whatever the slice and the key. The one in `mid` can, and Box gives you the call: `mid(1, 4294967295)`. The sum doesn't fit in a `u32`. Alone, `mid` takes about three seconds.

The sentence of the first claim is longer than it should be, and it doesn't name the reads. They belong to it: every read has to stay inside its slice, and every called function has to get what its `requires` asks for.

You don't have to take Box's word for it. Put the call into a test:

```blood
test "what Box found" { assert mid(1, 4294967295) == 2147483648 }
```

Blood's own VM stops inside `search.mid` with `integer_overflow`. Box found the input, and Blood confirms it.

## The repair, for every input

Write the middle the careful way.

```blood
    lo + (hi - lo) / 2
```

```console
$ box check .
  ! search.mid    Blood proved all 3 checks in advance, and checks its contract while the program runs

$ box antt check . --only mid
search.blood:4  search.mid  proved
  proved  entry is defined and admitted inputs cause no arithmetic or shift trap, including in the exit predicate
  proved  returns and satisfies ensures { m => lo <= m && m <= hi }
```

Now the two agree about the arithmetic: Blood's compiler removes all three checks, and Box proves that nothing traps. Box goes one step further, to the contract that Blood "checks while the program runs". The `requires` admits about 2^63 pairs of `lo` and `hi`, and for every one of them the result lies between the two. That is no sample. The whole check took 13 seconds: Box found a proof, and both AnTT kernels checked it, each in a new container without a network. AnTT is the proof checker that comes with [Rattle](https://github.com/anthropics/rattle).

`box antt build` keeps the proof files. `box antt verify` makes them again from your source and compares.

Would you rather keep the short version and tell the callers its limit? Box works that out too.

```console
$ box antt requires . --only mid
Conditions with which Box finds a proof. Nothing was checked by a kernel. A condition can be stronger than needed.
search.blood:4  search.mid
    requires lo <= 4294967295 - hi
```

## A loop, and an invariant that you didn't have to write

Blood has no syntax for loop invariants, so Box guesses them. With `--json` the report on `find` says what Box found, and what it took for granted:

> loop 1, `while lo < hi`: before each turn it assumes lo >= its value before the loop, hi <= its value before the loop, lo <= hi. Checked at the start and after a turn; that it then holds for every turn is a rule of Box
>
> a slice or Vec has fewer than 2^48 elements

The second line answers what you were about to ask. Yes, `find` has `(lo + hi) / 2` too. Between two `u32` values it overflows. Between two places in a slice it can't, because no slice is that long. Box doesn't hide what it relies on. It lists it with the claim.

Loops are where Box works hardest. It finds this proof in a second or two. But the proof has 11 MB of text, and the two kernels read it for about a minute and a half on our Mac. Once, when the Mac was busy with other work, a kernel was stopped at the usual limit of two minutes. Box then answers `unknown`, and never `proved` or `refuted`. `--timeout 600` gives the kernels more time.

Box doesn't claim that a loop ends: the clause holds "whenever it returns".

## The contract that you forgot

The example has two more functions. Here they are without their `requires`.

```blood
// One row of a table.
pub fn row(rows: [u32], i: u64) -> u32
{
    rows[i]
}

// The first row.
pub fn first(rows: [u32]) -> u32
{
    row(rows, 0)
}
```

```console
$ box antt check . --only row --only first
search.blood:30  search.first  refuted
  refuted  entry is defined and admitted inputs cause no arithmetic or shift trap, including in the exit predicate
  counterexample: search.first(rows.len() = 0) breaks entry is defined and admitted inputs cause no arithmetic or shift trap, including in the exit predicate in the Blood model
search.blood:24  search.row  refuted
  refuted  entry is defined and admitted inputs cause no arithmetic or shift trap, including in the exit predicate
  counterexample: search.row(rows.len() = 0, i = 0) breaks entry is defined and admitted inputs cause no arithmetic or shift trap, including in the exit predicate in the Blood model

$ box antt requires . --only row --only first
Conditions with which Box finds a proof. Nothing was checked by a kernel. A condition can be stronger than needed.
search.blood:30  search.first
    requires 0 < rows.len()
search.blood:24  search.row
    requires i < rows.len()
```

Nothing is wrong here as long as every caller keeps the bound. But nothing says that callers must. Box proposes the clause in the words of each function's own parameters, and `first` gets what `row` needs. It is a proposal: you decide whether it is what you mean. With the clauses in place, `check` proves `row`, and proves that `first` keeps the contract of `row`.

## Guess the input

Each of these is a small change to an [example](box-antt/examples). Guess the input before you ask Box. The live tests make each change, and run Box's answer in Blood's VM.

| Function | Change | Box answers | Blood's VM at that input |
| --- | --- | --- | --- |
| `ring.next` | `i + 1 < size` to `i + 1 <= size` | `i = 0, size = 1` | `ensures_violation` |
| `words.one_hot` | `requires n < 8` to `requires n <= 8` | `n = 8` | `shift_out_of_bounds` |
| `words.pair` | `<< 32` to `<< 31` | `a = 1, b = 0` | `ensures_violation` |
| `calls.step` | delete `if n == 0 { return 0 }` | `n = 0` | stops at the `requires` of the function that it calls |
| `tables.Store.size` | delete the test of the bound | `s.rows.len() = 0` | stops at the read, out of bounds |

In the first and the third, no check of arithmetic or of bounds can fail. Blood's compiler proves both shifts in `pair` with 31 as with 32. Only the contract notices, and only at an input that somebody has to think of.

## With Rox

Box is one of four engines behind [Rox](README.md), with Rattle for Rust, Vox for OxCaml and Lox for C++. Rox gives them one place in the editor, and one way to keep track of what is proved.

- **In VS Code.** **Verify** above a function shows which of Blood's checks the compiler proved, and which stay. **Box → Prove Blood Function with AnTT** asks the questions of this page and shows a counterexample with its values. **Replay the Last AnTT Proof** does it all again. **Inspect AnTT Proof Files…** opens the model, the goals and the kernels' log.
- **A lesson to play.** Rox 0.3.0 brings four lessons to VS Code, one each for Rust, OxCaml, Blood and C++. *Blood · Wrap a ring index* is the first row of the table above: prove the original, allow equality with one character, ask for the counterexample, repair it and replay.
- **Nothing lost unnoticed.** Save two runs with `box antt build`, and ask `rox compare old/verdicts.json new/verdicts.json`. For a midpoint that somebody "simplified" back to `(lo + hi) / 2` it reports `"proved_before": 3`, `"proved_after": 0` and `"lost": 3`, and exits 1. In CI, a change that loses a proof is a red build.
- **For your agent.** Every answer comes as JSON too, with a strict exit status: 0 if all is proved, 1 if something is open or refuted, 2 if an answer is missing. `rox work` lists what is open, with the input that breaks it. An agent that edits your Blood can show that it lost nothing.
- **Claims with names.** A [`rox.toml`](box-antt/examples/rox.toml) names the claims of a project, such as `pair_safe` and `pair_post`. `rat claims prove` asks the right engine for each, and keeps the evidence. A claim about Blood stands beside one about Rust or C++.
- **Across languages.** [`words.pair`](box-antt/examples/words/words.blood) packs two words into a key, and so does `FK::under` in [C++](box-antt/examples/bridge/under.cpp). With Lox, Box proves that they return the same key for all pairs of 32-bit words. Move the shift from 32 to 31 in the C++ alone, and the answer is `a = 1, b = 0`: 4,294,967,296 from Blood and 2,147,483,648 from C++.
- **A person in the loop.** **Approve the Rule** records that somebody read a contract. `box check --require-reviewed box-approvals.json` fails in CI when a contract changed after its review.

## On real code

BLean is an experimental implementation of Lean 4 in Blood, with a kernel that checks exports of Lean and Mathlib. Its package has 859 functions, the 43 helpers in its test files among them, and not one `requires`. In a copy of it, both kernels prove that 239 of the functions can't trap on any input that their contract admits.

- 140 are proved exactly as they were written.
- 99 need a `requires`. Box proposed 96 of these clauses itself. Most are for readers such as `s.rows[t.to_u64()]`, which count on their callers for the bound and don't say so. We wrote the other three, which speak about every element of a table.
- 25 of the 239 have loops, and 3 call themselves.

The clauses are in our copy and not in BLean. Its authors haven't reviewed them, so this measures Box, and it says nothing about BLean.

The other 620 functions have no proof from Box yet. Many use parts of Blood that Box can't read, for some the search runs out of room, and others lack a condition that Box can't propose. `box antt coverage` lists what stops Box, function by function.

## What a proof from Box says, and what it doesn't

- **It is about a model of your function.** Box reads the source of a definition that Blood has checked, and translates it. Both kernels check the proof about that translation, and accept no axioms. You trust Blood's check of the package, Box's reader and its model of the operations. Machine code, the stack and memory are outside of it.
- **Three rules are Box's own.** One turn of a loop from any state that the invariant admits stands for every turn. A function that calls itself is taken by its contract. A condition on every element of a sequence is assumed for the elements that the code reads. No kernel checks these rules, nor what Box read in Blood's library about a call. A report lists each of them with the claim that uses it.
- **`refuted` comes with an input.** Both kernels have checked that the input breaks the claim in the model. Without such an input the answer is `open`, which means that Box doesn't know. A turn of a loop that goes wrong refutes nothing, since the state before it may never occur.
- **`unknown` is no verdict.** Box can't read the function, a tool is missing, or a check ran out of time.
- **It reads a part of Blood.** Words with and without a sign, `bool`, structs, tuples, enums, `Option`, `match`, slices and `Vec`, loops, `mut` parameters, `fails`, and calls inside the package. It refuses generic types, `needs` and anything that reads a string. Of a number of library calls it knows when they trap, and not what they return. [The list](box-antt/README.md#scope-and-trust) is long and exact.
- **It says "I don't know".** Write the middle in `find` as `lo + (hi - lo) / 2`, and today Box answers `open`: "Box found no invariant of the loop that is strong enough". That is a gap in Box. The answer is still true.
- **It is young.** Blood calls itself early pre-alpha, and Box is a research preview. Box reads Blood 0.0.25, 0.0.26, 0.0.28 and 0.0.29, and refuses any other version by name. Blood has a new version almost every day, and [one script](box/dev/blood-upgrade.sh) holds the steps by which Box takes the next one in. Reviewers attack what it claims, and each hole that they found is a test now.

## Box beside Blood's own checks

| You ask | Blood | Box |
| --- | --- | --- |
| Can this `+` overflow, or this read leave the slice? | The compiler proves what it can and removes those checks. The rest trap when they fail. | No trap in the whole function for any admitted input, or the input that traps |
| Does the `ensures` hold? | Checked on each run | Proved for every admitted input, or refuted with one |
| Which `requires` is missing? | | Proposes it |
| Does the loop stay in bounds? | Each read is checked when it happens, unless the compiler proved it | Guesses an invariant, and proves a turn |
| The same result as this C++ function? | | One theorem, with Lox |
| Who checks the answer? | The compiler | Two AnTT kernels, on proof files that you can keep |
| What does it cost? | Part of every compile | Seconds to minutes for a function, and Docker |
| What does it cover? | Every program that Blood compiles | The part of Blood that Box reads |

Blood has more that Box doesn't touch: refinement types, property tests, and a model checker for designs. Box replaces none of it. `box check` starts from what Blood proved, and `box antt` goes on from there.

## Try it

You need Blood 0.0.25, a local Docker and the archive with the two kernels. [The Box walkthrough](box/README.md) says where to get them, also for an Intel Mac, where Blood itself runs in Docker.

```sh
cargo build --locked --release --manifest-path box/Cargo.toml
box="$PWD/box/target/release/box"
search=box-antt/examples/search

"$box" check "$search"
"$box" antt check "$search" --only mid --only find --only row --only first --timeout 600

bad=$(mktemp -d)
cp "$search/package.blood" "$bad"
sed 's|    lo + (hi - lo) / 2|    (lo + hi) / 2|' "$search/search.blood" > "$bad/search.blood"
"$box" antt check "$bad" --only mid
"$box" antt requires "$bad" --only mid
```

`box check` exits 1, since two checks stay in `find`. The first `antt check` proves all four functions and exits 0, after two or three minutes on our Mac. The second one exits 1, with the input.

Then take a function of your own. If Box proves it, you know something that no test can tell you. If Box refutes it, you have a new test. If Box can't read it, `coverage` says why, and we would like to hear of it in [an issue](https://github.com/querygraph/rox/issues).
