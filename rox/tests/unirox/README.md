# Rat client tests

The records and example manifest here are Rat’s hand-written `tests/claims`
at `f1b0b82`, with the [stale reply](stale/run.json) from `929d1dc`.
They contain no actual proofs. The live reader refuses records marked
as examples.

`cargo test --test unirox` runs the real CLI with the test executable as
its Rat process. The test double uses disposable copies of these answers
with a test marker and exercises the three exits. It never starts a
prover. The source files come from
[`box-antt/examples`](../../../box-antt/examples).

The [postage case](vox/rox.toml) follows the Vox `claims.t` example.
Changing the threshold from 5000 to 5001 makes the fee wrong at 5000.
The test simulates an evaluation in the Vox model. It rejects a record
that also says the two AnTT kernels checked this counterexample.
The [Rust client case](rust/rox.toml) rejects a record that omits the
panic question or claims success while that question remains open.

With Node 24 installed, run `ROX_TEST_EDITOR=1 cargo test --test unirox`
from `rox/` to check the same records through the VS Code adapter. The
test binary stays outside the extension. The adapter sends unsaved text
through a temporary overlay and compares the result with the CLI.

With a local combined build and VS Code available, set `ROX_TEST_VSIX` to
the absolute path of a VSIX built from the same client revision. The test installs
it in fresh temporary profiles and runs two editor sessions per project.
It supplies the same simulated Rat from outside the VSIX, approves the
equality, exports that decision and compares CLI replay on the original and
edited snapshots. The second session replays the repair and forgets the
approval. The Rust and OxCaml projects also exercise the unsaved edit,
CLI replay, repair and reopening. This is a client test even when the
VSIX contains live provers.

For a live engine test see [Box’s integration test](../../../box/tests/claims.rs).

## Rust engine

From `rox/` with Docker and the Rattle prover installed, run
`cargo test --locked --test engine -- --include-ignored --test-threads=1`.
The test calls the [same Rust request](rust.json) that Rat can issue from
the [sample project](rust/). The engine writes `result.json` and a native
`report.json` with a relative folder. The only absolute paths in a request
belong to the caller. The results can be compared after the project moves.

The claim asks whether the function is safe and never panics for Rattle's
x86-64 Linux target. The two answers stay visible under `asked`. Changing
`n / 2` to `n / n` leaves the safety question proved but opens the panic
question at zero. Replay reruns the check and compares the full output
directory with `saved`. Missing, extra or different files give exit 2.
This first case excludes dependencies, build scripts, generic functions,
external modules and caller-supplied rules.

## Live joint test

Use a clean checkout and a Rat with `claims check`, `claims prove` and
`claims replay`. [Rat `c800fa4`](https://github.com/querygraph/rat/commit/c800fa4485d97d84e82ac01a5b54cc9e26f4b1ab)
has these commands on `main`. The published Rat 0.3.0 predates them.
Set `RAT_ENGINES` to a local configuration file or use
`~/.config/rat/engines.toml`. The following excerpt uses the Intel Mac
setup. Supply the absolute paths on your machine.

```toml
[rox]
program = "/path/to/rox"

[box]
program = "/path/to/box"
[box.env]
BOX_BLOOD = "/path/to/box-blood"

[lox]
program = "/path/to/lox"
target = "x86_64-linux"
[lox.env]
FTLC = "/path/to/ftlc-project"

[vox]
program = "/path/to/vox"
```

At Rat `929d1dc` the engines inherit `PATH`, `HOME`, `TMPDIR`, `USER` and
`LANG`. Put other variables such as the Vox checker paths under
`[vox.env]`. Use the same configuration for the editor and CLI.
The `target` of a unit in `rox.toml` takes precedence over Rat's setting.
From `rox/` choose the absolute path of Rat and its expected digest.

```sh
ROX_RAT=/path/to/rat ROX_RAT_SHA256=EXPECTED_DIGEST ROX_PROGRAM=/path/to/release/rox \
  cargo test --locked --test joint -- --ignored --test-threads=1 --nocapture
```

Set `ROX_PROGRAM` and `ROX_PROGRAM_SHA256` to use a specific Rox executable.
By default Cargo supplies Rox. Both digests are printed and any supplied
pin must match. On Intel macOS with the Linux FTLC runner also set
`LOX_TARGET=x86_64-linux`. This changes only the C++ unit in the temporary
manifest. Run just one case by adding its name after `--nocapture`.

Each project uses an isolated Rat cache. The engine replacement case
uses `ROX_PROGRAM` as the first Rust engine and Cargo's test build as
the second. Set `ROX_OTHER_PROGRAM` to use a different second build.
They must have different digests. Only this case writes a temporary
engine configuration. It leaves the user's configuration intact.

### Native Linux x86-64

Build the four programs from separate clean checkouts. The 30 December
joint run used Rat `2d72a09`, Rox `965a9ab`, Box `59b1a44` and Lox
`74461b2`. For the earlier run the corresponding revisions were
`929d1dc`, `53ce526`, `47a0d58` and `9555ea1`.
Use Lox without the Intel Mac patch. Rat and Box can depend on different
Grotto commits, so keep their locked dependency trees separate.

Use the configuration above with the native Linux FTLC 0.4.24 binary
at `FTLC`. Leave `LOX_TARGET` unset. If Clang is outside the standard
search path, set `CLANGXX` and `LIBCLANG_PATH` under `[lox.env]`. Use a
matching Clang driver, resource headers and shared library. Set
`LD_LIBRARY_PATH` there too if the shared library needs it. Keep the
prepared Blood 0.0.25 launcher and its image digest together.

For Lox `17b8c8d`, Clang also needs the C++ standard headers for its
platform check. On a minimal host, put the matching include directories
in `CPLUS_INCLUDE_PATH` under `[lox.env]`. If using `blood-project`, keep
`box-blood` and the `.image` files of both programs beside it. Missing
headers or a missing launcher can stop the run before any proof.

Run the test binary on the Linux host with the project fixtures at the
paths used during compilation. The host needs the local Docker images
and access to its own Docker daemon. For a mixed-project run, add
`--exact mixed_project` after `--nocapture`. Then repeat with `header_only`
and `nearer_header`. These cases use the real tools. The Linux client
test with simulated Rat records is independent.

### OxCaml on Linux x86-64

The first [postage test](vox/postage/rate.ml) used Rox `53ce526`, Rat
`929d1dc` and [Vox `31b8f1a`](https://github.com/querygraph/vox/commit/31b8f1a550fbd24b13712b1f8274599735cb19b5).
The same case passed with Rox `698e18d`, Rat `c800fa4` and the same Vox.
In the Vox checkout, use OxCaml `5.4.0+ox` and run
`dune build --root . --profile release -j 1 vox/command/vox.exe`.
The development profile treats two unused parameters as errors.

The joint run used native kernels in a Debian 13 container without
network access. Match `antt`, `antt-core` and the library to
[Vox's checksums](https://github.com/querygraph/vox/blob/31b8f1a550fbd24b13712b1f8274599735cb19b5/vox/kernels/portable.json).
Vox reads the library with `git archive`, so `RATTLE` must name a Git
repository containing `3237c1496`. Set `RAT_ENGINES` to a file like this
one and adapt the paths to the installation.

```toml
[vox]
program = "/work/vox/_build/default/vox/command/vox.exe"
[vox.env]
PATH = "/home/vox/.opam/5.4.0+ox/bin:/usr/local/bin:/usr/bin:/bin"
RATTLE = "/work/rattle"
ANTT_BIN = "/antt/bin"
```

With the live test variables above, add `--exact ox_caml` after
`--nocapture`. Check that the call targets `x86_64-linux`. The unsaved
edit charges 499 on an order of 5000. The test requires stale replay,
then a counterexample attributed only to Vox. The repaired source must
prove and replay with exit 0.

For the same case on Intel macOS, build Vox with the same Dune command.
In `[vox.env]`, put the OxCaml switch's `bin` directory first in `PATH`.
In place of `RATTLE` and `ANTT_BIN`, set `VOX_ANTT_IMAGE` to the absolute
path of Vox’s `vox-antt-linux-amd64.tar.gz` and start Docker. The Vox
call targets `x86_64-macos` even though the kernels run on Linux.

### Headers on Intel macOS

The preview.5 launcher handles a single translation unit. For a project
with headers, Lox also asks FTLC to search the root of the snapshot
with `-I`. Build the [Rust launcher](../../examples/ftlc-project.rs) with
`cargo build --locked --example ftlc-project` from `rox/`. Copy
`target/debug/examples/ftlc-project` beside the unmodified Intel
`ftlc` and `ftlc-x64-linux` from an extracted combined build. Set
`FTLC` under `[lox.env]` to the absolute path of `ftlc-project`.
Keep the checker archive in its original position relative to those
files. Run `ftlc-project --version` to check the installation.

The project launcher also handles Lox's macro list for an inline
contract and the warning stream for overload resolution. It passes
the original compiler diagnostics through, including line and column
numbers. The preview still restricts file inputs to local quoted
headers. Full compiler tests need a separate setup that can link
and run FTLC's Linux executables.

The launcher delegates ordinary calls to the preview runner. For
`-I` it copies the pinned Linux compiler, translation unit and quoted
project headers to a disposable local container. The including folder
comes first, followed by the project root. FTLC gets the original
paths, including the search directory. No project directory is mounted.
Use native FTLC on Apple silicon and Linux.

### Check the C++ types before trusting an overload

The [packing example](../../../box-antt/examples/bridge/under.cpp) uses
built-in types and calls no other function. Keep other C++ results
on hold. The following small program shows why comparing widths,
signedness and constant values alone can miss a change in meaning.

```cpp
#include <cstdint>
constexpr unsigned choose(unsigned long)      { return 1u; }
constexpr unsigned choose(unsigned long long) { return 2u; }
constexpr unsigned choose(long)               { return 3u; }
constexpr unsigned choose(long long)          { return 4u; }
static_assert(choose(uint64_t{}) == 1u);
static_assert(choose(int64_t{}) == 3u);
static_assert(choose(UINT64_MAX) == 1u);
static_assert(choose(INT64_MAX) == 3u);
```

Feed the source on stdin to each compiler with
`-std=c++23 -O3 -fsyntax-only -x c++ -`. FTLC 0.4.24 and Debian
Clang 19.1.7 on x86-64 Linux accepted all four assertions. Clang
23.1.3 with the Intel Mac SDK selected 2, 4, 2 and 4. Lox `17b8c8d`
can therefore translate a different call from the one FTLC compiled.
For a replacement, require either matching calls or an explicit refusal.

#### Results with Lox `17b8c8d` and PluPlu `72dc8cb`

The Lox suite checks more C++ than the joint packing example. The
following results are for the candidate on 29 December. Both hosts
passed all 15 ordinary unit tests and both `make lox-interop` cases.

| Setup | Admission groups | Live Lox bridge cases |
| --- | --- | --- |
| Linux x86-64, Clang 19.1.7, native FTLC | 9/9 | 6/11 |
| Intel macOS, Clang 23.1.3, preview FTLC runner | 7/9 | 3/11 |
| Same Intel Mac with full inputs sent to Linux FTLC | 9/9 | 7/11 |

Both Intel runs required a local change to use the x86-64 FTLC value
of `O_DIRECT` (16384) in the assertion and the Clang definition. The
preview runner restricts includes and cannot link test programs.
For the third row, a private test driver ran FTLC and its Linux
executables in a guest and ran the Clang builds on macOS.

With the full inputs, Clang on both hosts stopped at `__builtin_ftl_vop`
in the reader and kernel cases. On the Mac two PluPlu builds reached
the same error in `check.cpp`. On Linux they stopped earlier at the
`size_t` declaration of `kara_scratch` in `bignum.cpp`. The Linux
sanitizer build of the maximum test also failed to link `G`.

For `FK::under`, the two hosts produced matching module hashes with
Box `eb535e2` and Rat `c800fa4`. The SHA-256 of `Code.antt` still begins
with `08b40541`. The hash of `Word.antt` changed from `3f7ddfea` to
`86fe3b88`, so both runs proved the equality from scratch. The new
binding records unsigned 32-bit inputs `row` and `sub`, an unsigned
result, no instances and no domain restrictions. The two reports name
different Clang builds. Compare the report bytes **within** each run
as they pass from Lox through Rat to Box.

#### Lox `0a48482` with Box `a822677`

The four joint tests ran with Rat `c800fa4`, FTLC 0.4.24 and Blood
0.0.25. The Blood launcher is `box/dev/linux-blood.sh` from
`217f3d8` (SHA-256
`d4dd10e4aed24924af6d2d028fe69f70fb2fc3083005407e8e700685a54efa68`).
The launcher allowed both the inventory and the caller query.

| Lox | Linux x86-64 | Intel macOS |
| --- | --- | --- |
| `9555ea1` | 4/4 in 674.36 s | 4/4 in 647.01 s |
| `0a48482` | 4/4 in 600.18 s | 4/4 in 726.88 s |

These are elapsed times for a suite that includes edits, refusals
and repeated checks. The newer Lox generated the same four files as
`17b8c8d` for the reviewed binding. Changing the C++ shift from 32
to 31 changed `Code.antt` to `759a6156…`. The other three claims
were reused. Both kernels checked the disagreement at inputs 1 and
0, with 4294967296 on the Blood side and 2147483648 on the C++ side.
After restoring the shift, proving and replay both succeeded.

On the Mac, repeat the overload probe with Lox’s
`-include src/frontend/apple.h`. The raw SDK still selected 2, 4,
2, 4. With the prelude Clang selected 1, 3, 1, 3, as FTLC does.
All four overload results proved on both hosts. The compiled FTLC
assertions also confirmed `O_DIRECT == 16384` and `MADV_HUGEPAGE == 14`.
Lox refused to model direct uses of these system macros.

For the reference condition, use `unsigned reference(const unsigned &)
{ return 1u; }` with a separate `Spec` returning 1, then 2. The first
proved and the second was refuted. Each report and both Rox readers
preserved “parameter 1 denotes a live, initialized object with stable
contents”. With an inline rule Lox requires a named parameter.

The wider runs on both hosts passed all 18 unit, 14 admission and
three closed kernel cases. The five other suites passed 38/38 on
each host. On each host the `rox` test in `tests/rats.rs` produced
six fresh reports. Together they proved 49 rules and checked safety,
absence of panic and termination for 21 functions. They used Rats
`bead621` and Rattle `3237c1496`.

| Suite | Linux x86-64 | Intel macOS | Intel elapsed |
| --- | --- | --- | --- |
| Claims | 3/3 | 3/3 | 37.82 s |
| Differential | 3/3 | 3/3 | 308.30 s |
| Features | 27/27 | 27/27 | 1116.75 s |
| Integer | 3/3 | 3/3 | 1.04 s |
| Order | 2/2 | 2/2 | 3.23 s |

The PluPlu `72dc8cb` bridge passed 11/11 on Linux and 7/11 on
Intel macOS. The Mac used a test driver that ran FTLC and its linked
x86-64 programs on Linux and ran Clang and its builds on macOS.
The Mac failures came from Clang reading Linux code against the
Mac SDK, before any proof. Two examples isolate the problem.

```cpp
// mincore.cpp
#include <sys/mman.h>
#ifdef __linux__
int resident(void *p) {
    unsigned char in[1];
    return mincore(p, 1, in);
}
#endif
unsigned keep(unsigned x) { return x; }
```

```cpp
// noreplace.cpp
#include <sys/mman.h>
#ifdef __linux__
#ifndef MAP_FIXED_NOREPLACE
#define MAP_FIXED_NOREPLACE 0x100000
#endif
int flags() { return MAP_FIXED_NOREPLACE; }
#endif
unsigned keep(unsigned x) { return x; }
```

Run `lox model mincore.cpp --only keep --json` and repeat with
`noreplace.cpp`. Linux accepted both. Intel macOS returned 2 on
each. In the first example FTLC selected the Linux call, but the
Mac SDK's third argument is `char *`. In the second FTLC saw the
system macro and skipped the fallback. The Mac SDK has no such
macro. Removing the conditional block and keeping the header
made the control pass on both hosts.

With the earlier Rox reader both hosts passed the two interop tests.
With the revised reader both old tests stop at the first comparison.
They expect exit 1 for a loss against an unversioned inline proof.
Rox withholds that proof, reports zero losses and returns 2. The
affected functions are `Counter::advance` and `limit`.

#### Lox 0.1.1 on Intel macOS

At `df2b206` both small cases above and the control return 0. With
the same FTLC launcher and PluPlu `72dc8cb`, four bridge tests
still stop in Clang before a proof of the selected code. Each
reports an undeclared `POSIX_FADV_DONTNEED` from `src/reader.cpp`
line 3262. Line 3274 also uses `POSIX_FADV_WILLNEED`.

Save this example as `fadv.cpp` and run
`lox model fadv.cpp --only keep --json` on the Intel Mac.

```cpp
#include <fcntl.h>
#ifdef __linux__
int advise(int fd) {
    return posix_fadvise(fd, (off_t)0, (off_t)1, POSIX_FADV_DONTNEED);
}
#endif
unsigned keep(unsigned x) { return x; }
```

Try the same call with `POSIX_FADV_WILLNEED`, then with `4`.
All three return 2 at this revision. The literal exposes the missing
function declaration. Removing `advise` while keeping the header
gives a model for `keep` with exit 0. FTLC 0.4.24 on x86-64 Linux
compiled these checks against its own `<fcntl.h>`.

```cpp
static_assert(POSIX_FADV_DONTNEED == 4);
static_assert(POSIX_FADV_WILLNEED == 3);
static_assert(sizeof(off_t) == 8);
int (*check_fadvise)(int, off_t, off_t, int) = &posix_fadvise;
```

Linux x86-64 accepted all three examples and the control. The four
affected Intel tests are `actual_reader_and_fast_kernel_preconditions`,
`reader_links_round_trip_with_a_six_bit_mark`,
`pluplu_helpers_match_their_compiled_code` and
`two_kernels_and_native_round_trip`. Their status is independent
of the packing example.

The type behind `off_t` matters. With `<fcntl.h>`, FTLC accepts
`static_assert(__is_same(off_t, long));`. On this Mac, Clang with
Lox's `apple.h` accepts `long long` instead. Both are eight bytes.
Save the overload test below as `off-type.cpp`. On both hosts,
`lox assess off-type.cpp --only keep --json` returns 2 because
`off_t` comes from a system header.

```cpp
#include <fcntl.h>
constexpr unsigned choose(long) { return 3u; }
constexpr unsigned choose(long long) { return 4u; }
//@ returns 3u
unsigned keep() { return choose(off_t{}); }
```

We also checked the full `reader.cpp` after preprocessing with FTLC.
Defining both flags for Clang exposed two calls to the undeclared
`posix_fadvise`. Adding `extern "C" int posix_fadvise(int, long, long, int);`
in a temporary header cleared the syntax errors. FTLC confirmed the
function pointer type. This only tests parsing. On Linux,
`lox model fadv.cpp --only advise --json` returns 2 because the
call has no definition.

#### Rox with Lox `df2b206` and Box `a822677`

With Lox `df2b206` and the revised Rox reader, `make lox-interop`
passed 2/2 on Intel macOS (56.92 s) and Linux x86-64 (27.61 s).
Repeating the separate `Spec` example above gave `parameter 1` in
both `parameters[0]` and `types[0].path`. The condition was unchanged.
The refutation read “Failed for parameter 1 = 0. Got 1, expected 2”.
The editor tests exercised both sets of reports. For each example
the two hosts agreed on the contract and digest. Both digests
changed from `0a48482`, so review the new contracts before approval.

Both hosts also assessed the original `volume.cpp` inputs from
the archived `limit` example. Changing the returned cap to 99
refuted the rule at 101. With the full 0.1.1 reports, `rox compare`
returned 1 and counted two losses, one for the function and one
for its `ensures` clause. With only `verdicts-1`, it returned 2,
withheld the unversioned proof and counted zero losses. `rox work`
kept the refutation visible in both formats.

With Box `a822677`, Rat `c800fa4`, FTLC 0.4.24 and Blood 0.0.25
through the same launcher, all four joint cases passed on Intel
macOS (908.64 s) and Linux x86-64 (818.91 s). The original and
edited `FK::under` models matched the corresponding `0a48482` files
on both hosts. The binding has two unsigned 32-bit inputs, an
unsigned result, no instances and an empty domain list. Changing
the shift to 31 refuted the equality at 1, 0 on both hosts. The
other three claims were reused. Both repairs replayed. The PluPlu
failures blocked adoption of this revision.

The `rox` test in `tests/rats.rs` passed on Intel macOS (191.03 s)
and Linux x86-64 (183.02 s). Three reports per host covered
flow, layout and script in Rats. Three more covered definedness,
lifetime and synchronization in Lox. Each host proved 49 rules
across 21 functions.
All 12 reports recorded fresh proofs and zero cache hits. Sources,
functions and verdicts matched across hosts and against `0a48482`.

#### Lox 74461b2 on Intel macOS and Linux x86-64

All four failing Mac cases passed in 548.70 seconds with FTLC
0.4.24 and the same PluPlu inputs from `72dc8cb`. The round trip
checks 43 exports and links two clients to the same output name.
The first attempt failed when the local compiler launcher refused
to replace the first executable. After the launcher changed to
replace the file on successful linking, a control returned 7 and
then 11 from the same path. The Lox and FTLC inputs stayed fixed.

On both hosts the admission case passed, as did all seven separate
selections of `keep`. Lox can read a file containing the declaration
of `posix_fadvise`, both flags and a function calling it. Asking for
the calling function itself still returned 2, as did using `off_t`.

With Rox `965a9ab`, both tests in `make lox-interop` passed on Intel
macOS (66.21 s) and Linux x86-64 (39.07 s). Each host assessed both
`volume.cpp` files and both specifications for the unnamed reference.
Their contracts, digests, verdicts and counterexamples agreed with
one another. The two failures reproduced 99 at 101 and 1 instead
of 2 at `parameter 1 = 0`. Comparing the complete volume reports
returned 1 with two losses. Comparing only the portable verdicts
returned 2 with one withheld proof and zero losses. Both work lists
kept the counterexample. The five editor command tests passed with
each host’s reports.

#### The four claims with Box `59b1a44` and Lox `74461b2`

The joint run used Rat `2d72a09`, the same Rox reader `965a9ab`,
Blood 0.0.25 and FTLC 0.4.24 on Intel macOS and Linux x86-64.
Only the C++ shift changed, from 32 to 31. The original project
proved all four claims. Replay refused the edit with exit 2. A
fresh check returned 1 and only `pair_is_under` was refuted.
Both AnTT kernels checked the same example on both hosts.

| Input | Blood `pair` | Edited C++ `FK::under` |
| --- | ---: | ---: |
| `a = 1, b = 0` | 4294967296 | 2147483648 |

On each host replay confirmed the refutation. Restoring the shift
and proving again gave exit 0 on replay. Withholding a required
artifact from that proof made replay exit 2.

Each of the four captures had 47 files whose SHA-256 digests
matched Rat’s evidence. For each shift the AnTT project and the
three model files were byte-identical across the hosts and to the
corresponding run with Box `a822677` and Lox `df2b206`. The
inputs, bindings, function records and target agreed too. This
comparison covers the reviewed example. It does not validate other
C++ translations.

#### Box and the existence of an input

For an independent run at the current pin, copy the
[words project](../box/words/) to a temporary directory. Change
`at72` to `seventy` and each `72` to `70` in `words.blood`.
From its parent directory run these commands, inspecting each exit
code before continuing.

```sh
box antt build words --out record --only words.seventy --json
box antt verify words record --only words.seventy --json
rox work record/report.json
rox work record/verdicts.json
```

Box `59b1a44` returned 2 on both commands with Blood 0.0.25 and
0.0.26 on Intel macOS and Linux x86-64. Both kernels accepted the
terms without axioms. Box could not establish that any input met
the precondition. Build returned the report and verify gave a
diagnostic with no JSON. Both work lists and the editor kept the
reason and the two unknown answers. Neither answer counted as proved.

The saved reader fixtures below keep the original threshold of 72.

Both [Box `2553b7b`](../box/legacy.json) and
[Box `be8c181`](../box/unknown.json) checked the same
[Blood 0.0.25 source](../box/words/words.blood) with both kernels.
The function reads `v[72]`. Every element must be nonzero, the
length must exceed 72 and the first two entries must differ.
For example, a vector of 73 ones with the first entry changed to
two meets these conditions. Box could neither find such an input
nor establish that none exists.

Box withdrew `be8c181` over a separate problem involving a condition
on a sequence other than a plain parameter. Use these archived
reports solely to exercise the reader. From the repository root,
with a source build of Rox, run the following commands.

```sh
rox work rox/tests/box/unknown.json
jq '.verdicts' rox/tests/box/unknown.json | rox work -
rox compare rox/tests/box/legacy.json rox/tests/box/unknown.json
```

The `be8c181` build exited 2. Both work lists keep the safety and postcondition
questions open with verdict `unknown`, no proofs to preserve and
the reason in `why`. The loop postcondition only promises a result
when the call returns. The old Box exited 0 and put its warning in
`given`. Comparison exits 2 with that baseline withheld, zero losses
and zero gains. A Box `verify` on this unknown case also exited 2
and emitted a diagnostic without a JSON report. The editor reads the
saved build report.

To check the readers against one another, the regression test takes
a copy of the unknown report, marks just one answer proved and labels
the function partial. The reason in `why` still says that Box could
not establish whether any input meets the precondition. Rox rejects
this contradiction in the complete report and in a portable export,
including on either side of a comparison. The editor offers no proof
from the inconsistent export. This case uses a deliberately changed
record. The original reports above came from Box.

Earlier reports can name the rule about every element without the
warning about inputs. The two versions start the next sentence
with “Callers prove it” and “Who has to keep it proves it”.
Neither identifies a corrected Box executable. The reader withholds
positive claims using either wording. In a mixed result it retains
the counterexample and marks only the positive part for a new proof.
The editor shows the refutation first.

### Cases

Use a Rat with the replay behavior in `929d1dc` or later. When a named
file has changed, Rat returns `stale` for the affected claims and
`not_run` for the others before launching an engine. Rox names the
problem and publishes no current verdicts. A new check can still reuse
the unchanged claims.

| Case | What it checks |
| --- | --- |
| `mixed_project` | Direct Rat check and replay, CLI replay, unchanged reuse, selection, stale Blood, specification, companion and C++ edits, the two-kernel witness, work, comparison, repair and a withheld artifact |
| `translation::packing_models` | Compare Lox's report and modules with Rat's digests and Box's copies. Check the packing inputs, signedness, instances and domain where reported. Read both expressions, try 64 one-bit inputs and inject the same bad shift into both models in memory. This cannot certify a translator. |
| `header_only` | A change to a quoted local header invalidates replay even with identical C++ source |
| `nearer_header` | A new header shadows a project include even when the two files contain the same bytes |
| `rust` | The safety and panic answers, the open division at zero and repair |
| `unsupported_rust` | One proved function and one unknown generic function together, including replay and exit 2 |
| `requests::superseded` | A newer check on the same project cancels the outstanding proof and retains the current evidence |
| `requests::replaced_engine` | A change to the executable invalidates replay and forces a fresh check even when all sources are unchanged |
| `requests::proposed_repair` | A proof over a suggested edit to the Rust body can succeed while the original failure remains replayable |
| `ox_caml` | The failing fee at 5000, checked by the Vox model, and repair |

The [live suite](../joint.rs) makes disposable copies and reports the time
and exit of each command, including a failure. It rejects example and
simulated evidence. The normal test suite compiles these cases and skips
their execution. Record their real outcomes separately from client tests.
See also the [installed editor check](../../../editors/continuous/README.md#unirox-project-commands).

## Conditional Blood claims

The [conditional suite](../conditional.rs) uses a second configuration.
Keep the first joint tools for the preceding tests. Use Rat `46e67c4`,
Box [`9be2792`](https://github.com/querygraph/rox/commit/9be279297d711836a3627c464e037343a2402611)
and Blood 0.0.25 with both AnTT kernels. Choose the candidate Box under
`[box]` and its Blood executable under `[box.env]`. Use a Rox CLI with
the same reader as these tests. From `rox/` run

```sh
RAT_ENGINES=/path/to/conditional.toml ROX_RAT=/path/to/rat \
  cargo test --locked --test conditional -- --ignored --test-threads=1 --nocapture
```

The [example](conditional/rox.toml) asks only about calls that return.
`weaker_proved_clause_still_fails_review` approves `r > n`, then proposes
`r >= n` in an overlay. Both statements are provable. The test requires
a failed review and exit 1 even though Rat returns 0 on the proposal.
The original review and evidence are kept outside the proposed project.

`returned_value` edits the postcondition without saving, checks and
replays the counterexample, compares the two reports, then repairs and
replays. `traps_loops_and_recursion` also asks for a stronger promise,
a loop and a recursive call. An unanswered stronger claim must remain
visible beside a proved conditional one. The trusted rules for loops
and recursive calls must appear in the reviewed assumptions.

### Blood queries on Intel macOS

The original [Linux Blood launcher](../../../box/README.md#using-linux-blood-from-an-intel-mac)
does not support the new inventory and caller queries. After preparing
it, copy the two launcher files into a separate directory. From `rox/`
build the [Rust launcher](../../examples/blood-project.rs) for that image.

```sh
dir="$HOME/.local/box/conditional"
mkdir -p "$dir"
cp "$HOME/.local/box/0.0.25/box-blood" "$HOME/.local/box/0.0.25/box-blood.image" "$dir/"
ROX_BLOOD_IMAGE="$(cat "$dir/box-blood.image")" cargo build --locked --example blood-project
cp target/debug/examples/blood-project "$dir/"
cp "$dir/box-blood.image" "$dir/blood-project.image"
"$dir/blood-project" --version
```

Set `BOX_BLOOD` in the second configuration to the absolute path of
`blood-project`. Box reads the image digest beside that program. The
program checks both copies of the digest and the original launcher
against the build. For the two new queries it copies visible
Blood sources into a temporary local container and populates its own
store. It delegates existing operations to the prepared launcher.
