# A review of Box, with proposals

30 December 2026, by the session that wrote most of Box. It covers the companion `box-antt` and the `box` command (13,500 and 3,700 lines of Rust), the tests, the documents, the work on BLean and the candidates for Rox 0.3.0. Every number was measured on this day on the Intel Mac, with Blood 0.0.25 and the code of `59b1a44`, unless a line says otherwise. These are proposals. Nothing here is done yet, except where it says so.

**In short.** Box keeps its verdicts honest, and what it says can be checked again. Its weak side is how it is defended: reviewers found the faults, and the tests didn't. Three things should come first: tests that look for a wrong proof by themselves (1), a time limit that doesn't change a verdict on a busy computer (4), and `box-antt` in CI (8).

## What holds up

- **A verdict means one thing.** `refuted` needs an input that both kernels checked. `open` and `unknown` stay apart, and each has its own exit status. An unsatisfiable `requires` earns nothing.
- **Evidence can be made again.** `build` keeps the model, the goals and the kernels' log with hashes, and `verify` recreates them from the source.
- **Blood's VM is asked too.** Most of the 15 live tests also run their example in the VM on fixed inputs, and the counterexample that Box found.
- **What Box takes for granted is listed** with the claim: the rules for loops, recursion and conditions on every element, what it read in Blood's library, and that a slice has fewer than 2^48 elements.
- **The search counts steps**, so its result is the same on every computer. The kernels' limit is the exception (4).
- **Faults were handled in the open.** [ROX.md](ROX.md) names the commits that must not be pinned, with what was wrong and which test holds it now.

## What is weak, and what to do

### 1. Reviewers found the faults, and the tests didn't

In three days, five faults were found that let Box call something proved that wasn't:

| Fault | In | Found by |
| --- | --- | --- |
| A trap before a `?` that leaves the function was dropped | `f964bd3` to `6e9c566` | comparing with the VM |
| An equality held where Blood traps | `da836e5` | the Astra review |
| A clause about every element was an empty promise | `d22f34a` to `3d1f7df` | Rat |
| A clause could go unread | `be8c181a`, a candidate | Rat |
| The guard accepted a side that "asks for nothing" under `!`. No Blood text is known that got through | `1d5d189` | Rox |

Each is a test now. But the next one will again be found by whoever reads most carefully, unless the tests begin to look for it.

- **A suite that may never say `proved`.** One folder of small Blood functions and models, each of which traps or breaks its clause. The test fails if any of them is proved. Every fault above goes in, and every new one. Today such cases are spread over 61 unit tests.
- **A ledger of guards.** For each guard (`admits`, `entry`, `assumes`, `keep`, the refusals in `Kind::Every`) a line that names the test which fails without it. I checked this by hand for `entry`, by taking it out. It can be mechanical: a feature that switches one guard off, and a test run that must fail for each. `cargo-mutants` does the same for every line, and would be a download.
- **Random programs against the VM.** The first fault in the table was found by comparing with the VM. Generate small functions from the part of Blood that Box reads, with inputs at the edges, and compare Box's model with the VM: the same value, or a trap in both. One disagreement is a fault in the reader, which no kernel can see. This is the cheapest strong check that Box doesn't have.
- **No candidate without another reader.** Rat and Rox read each rule before the pin for 0.3.0. Make that the rule for every commit that widens what Box calls proved.

### 2. Three rules stand outside the kernels

One turn of a loop for all turns, a recursive call by its contract, and a condition on every element for the elements that are read. The kernels check everything else. The argument for each rule is in [ROX.md](ROX.md), in prose, and how they work together is argued nowhere in one place.

- **Write it down once**: the model of a function, each rule, and why they hold together. Then ask for a review of that page alone.
- **Move the loop rule into AnTT.** State once, for any state, step and invariant: if the invariant holds at the start, and a turn keeps it, then it holds after any number of turns. The proof is one induction. Each loop then uses the theorem, and "a rule of Box" leaves the list for loops. Try it first on `turns.count`. The same idea serves for a condition on every element: a real "for all" in the hypothesis, and a use of it per read.
- Recursion needs an induction on depth, which is harder to state. Leave it for last.

### 3. The reader is the largest thing that you have to trust

`blood.rs` has 5,257 lines, written by hand from Blood's documents and from trying. It finds names, infers widths and knows a list of library calls. Blood is pre-alpha and moves fast: this work already had to read 0.0.24, 0.0.25 and 0.0.26.

- **Ask Blood more, and guess less.** Box asks Blood for the functions of a package, for the text of a definition and for its callers. Blood also has `show --sig` and `show --expanded`, which Box doesn't use: try them first. A typed tree of a definition would replace Box's own name lookup and its widths, and would be a request to Blood's authors.
- **Library facts as a table**: one line per call with the file and line of Blood's library that it was read from, and a test that compares the signature with the `std.sig` of each accepted version.
- **One command to accept a new Blood**: the live tests, the table above and the 239 functions of BLean with the new version, and only then its number in the list.

### 4. A verdict can depend on how busy the computer is, and on what else was asked

- **Time.** A kernel run is stopped after 120 seconds on the clock. `Checker.constructor` was proved twice alone and was `unknown` once among 239 at a load of 20. `search.find`, the example of [WHY-BOX.md](WHY-BOX.md), takes 96 seconds and was `unknown` once at a load of 19. The search already limits the size of a proof by steps, so the clock only has to catch a hung container. Limit processor time inside the container (`docker run --ulimit cpu=..`), and keep the clock as a far wider net. Then the same proof gets the same answer on a busy day.
- **What else was asked.** The search keeps state in seven thread-local variables: two stores of what it learned (`VAIN`, `HINTS`), two that are emptied by hand (`PAST`, `WRITES`) and three settings that are swapped in and out. I know of no wrong result from them. But no signature shows them, and no test says that a function gets the same proof alone as in a group. Test that on a sample of BLean, by comparing the proof files. Then pass the state as a value and start it new for each function. That also makes room for several functions at once, which Alexy proposed.
- **Evidence folders** of `box claims` still depend on which claims are asked together. This is open from the Astra review.
- **Claims are known by their sentence.** `rox compare` matches claims by text, so better wording would look like a lost proof. Give each claim a fixed name (`safety`, `postcondition`, `equality`) beside its sentence.

### 5. Proofs are large, and the kernels are where the time goes

| Function | Proof text | Steps | Time | Of that, in Box itself |
| --- | --- | --- | --- | --- |
| `search.mid`, one line | 1.9 MB | | 13 s | |
| `search.find`, a loop of 9 lines | 11.6 MB | 34,000 and 35,500 | 96 s | 1.9 s of processor time |

Box finds the proof of `find` in under two seconds. The rest is two kernels reading 11.6 MB, and Blood in Docker.

- **Measure first.** Put the time of each part and the size of the proof into `report.json`. Without them every claim about speed, also in [WHY-BOX.md](WHY-BOX.md), is a stopwatch.
- **Share lemmas.** The proof spells out each path bit by bit. Lemmas about an adder or a comparison, proved once in `Word.antt` and used by name, should shrink it by much. Measure on `find`.
- **Keep what was proved.** A store of verdicts by the hash of model, goals and checker image makes an unchanged function free the second time. It has to be asked for, and `verify` never uses it.
- **Run the two kernels at the same time** where two processors are free.
- Later, and only if the above is not enough: a checker for the search's certificate that is itself proved in AnTT, so that a proof is a small certificate and one evaluation.

### 6. Coverage: go by what BLean shows

Both kernels prove 239 of BLean's 859 functions, 140 as they are. Of the rest, most can't be read, and most of those that can be read stop at the search limit.

- **`requires` should propose conditions on every element.** The three clauses of that kind were written by hand, and most of the open functions of BLean's kernel read an index out of an element. This is the largest gain in sight.
- **The careful midpoint in a loop.** `find` with `lo + (hi - lo) / 2` is `open` today, and with `(lo + hi) / 2` it is proved. A fan will try exactly that. The guess needs `lo <= hi` to survive the subtraction.
- **An input for a fault in a loop.** A loop never refutes, so an off-by-one in a loop gives `open` and no input. Run the model on small slices and edge values, and let the kernels check the one run that traps, unrolled for that input.
- Then what stops whole functions: `needs` (33 in BLean), `try` (16), inner `defer` (24), generic functions with their uses, `Checker.unfolds` (shared conditions, proved once).
- **`requires --patch`.** The 96 clauses went into BLean's copy by scripts of mine. Box should write the patch itself, and then run the package's own tests in the VM, which is a cheap way to catch a clause that is too strong.

### 7. Words, and the first five minutes

- **The claim is one long sentence**: "entry is defined and admitted inputs cause no arithmetic or shift trap, including in the exit predicate". It also covers a read out of bounds, which it doesn't say: `row` is refuted under this sentence, and its only trap is a bound. Give it a short line ("never traps", "keeps its `ensures`") and keep the exact text one step away.
- **A counterexample should name the place**: "`mid(1, 4294967295)`: `lo + hi` overflows at line 8". Today it repeats the claim.
- **Print the test, and offer to run it.** Every live test turns a counterexample into a Blood test by hand. `--test` could print it, and `--run` could say "Blood's VM stops there too, with `integer_overflow`". That is the most convincing line Box can show to somebody who trusts Blood.
- **`box setup` should try one proof.** It names the Blood that it found. It doesn't say whether Docker answers, whether the checker image is loaded, or how long a first proof takes.
- The reason "it fails for some result that Box leaves open, of the library or of an inner call" doesn't say which call. Name it.

### 8. Tests and CI

- **CI runs none of `box-antt`**: no format check, no clippy and none of its 61 unit tests, which need no Docker and take a minute or two. Add them. This is also still open from the Astra review.
- **The live tests run only by hand.** They need Blood, Docker and the image: a nightly run on one prepared computer would do.
- **BLean as a kept measure.** The scripts, the list of clauses and the 239 names are in `~/work/box` on one computer. Put them into the repository with the commit of BLean, and fail when the count drops.

### 9. Documents

- **ROX.md is almost 500 lines of history.** Split it: a page of state and next steps, the soundness arguments (2), and a log.
- `box-antt/README.md` is a tutorial and a reference in one, on 500 lines. With [WHY-BOX.md](WHY-BOX.md) in front, the tutorial can be short and the reference can be exact.

### 10. With Rox

- **A second Blood lesson**: the midpoint that passes its test. It shows a trap, where the ring shows a broken clause, and it ends with Blood confirming Box. The example and its live test are there.
- **A `rox.toml` for any Blood package**, written by `box` from the functions that have a contract, so that `rat claims prove` works without writing a manifest by hand.
- The Blood launcher that the extension packs still names an image that only our Docker has. Rox is changing that for 0.3.0.

## In which order

1. The suite that may never say `proved`, and the ledger of guards (1). Small, and it protects everything after it.
2. Processor time for the kernels, and times in the report (4, 5). Small, and it ends verdicts that change with the load.
3. `box-antt` in CI (8). A few lines, in a file that Rox owns too.
4. Random programs against the VM (1). A few days, and the best protection for the reader.
5. The careful midpoint in a loop, then conditions on every element in `requires` (6).
6. The loop rule in AnTT (2), after a trial on one example.
7. Shared lemmas (5), measured on `find`.
8. Words and `--run` (7), together with Rox, since reports and the editor show them.
