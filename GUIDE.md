# Which line can panic?

Here are three small functions. They compile without a warning, and each looks fine at a glance.

```rust
pub fn midpoint(low: usize, high: usize) -> usize {
    low + (high - low) / 2
}

pub fn swap_ends(items: &mut [u32]) {
    if items.len() > 1 {
        let last = items.len() - 1;
        items.swap(0, last);
    }
}

pub fn average(items: &[u32]) -> u32 {
    let mut sum: u32 = 0;
    for item in items {
        sum += *item;
    }
    sum / items.len() as u32
}
```

One of them can never panic. The other two can, in three places. Try to find them before you read on.

Rox finds them in 13 seconds, without a test, an annotation or a change to the file:

```text
$ rox check first.rs
first.rs
  ! midpoint   safe, may panic
      line 2: the subtraction may go below zero, when `high < low`
        low + (high - low) / 2
  ✓ swap_ends  safe, never panics
  ! average    safe, may panic
      line 15: the addition may overflow
        sum += *item;
      line 17: may divide by zero
        sum / items.len() as u32
3 functions: 3 safe, 1 never panics. 13 seconds.
This covers Rattle's build of the code, and not rustc's. Running out of stack or memory isn't covered.
```

`swap_ends` subtracts, indexes and swaps, and yet it is marked with a tick. That tick isn't the result of trying many slices. It stands for a proof about every slice there can be.

## What Rox is

Rox checks ordinary Rust. You keep your `.rs` files, your editor and `rustc`. Rox makes a private copy of your code, and hands it to [Rattle](https://github.com/anthropics/rattle), a Rust compiler that proves things about what it compiles. Then it tells you in plain words what was proved, and about which line there is still a question.

It is for you if you write Rust and would like to know which functions can bring your program down. You don't need to know anything about proofs.

[Vox](https://github.com/querygraph/vox) does the same for OxCaml, and has [a guide of its own](https://firstpair.org/read/vox/). The two share their editor and most of their ideas.

## What Rox isn't

Read this part before you rely on a tick.

- **The proof is about Rattle's build of your code, not `rustc`'s.** If the two compilers understand a line differently, the proof is about Rattle's reading.
- **Rattle is a research preview with known holes.** Take a proof as strong evidence, not as a guarantee.
- **Cargo's usual builds aren't the build that was proved.** The chapter on [what a tick covers](#what-a-tick-covers) shows the three settings that matter.
- **Rox can't read all of Rust.** When it can't, it says so and claims nothing. In a project with many dependencies, that can be most of the functions.
- **A tick doesn't mean that the answer is right.** A function that never panics can still return the wrong number. For that, you need [a rule](#say-what-it-returns).

# Install Rox

You need three things:

- **Docker**, running. Rattle works inside a container.
- **A Rust toolchain**, if your code uses other crates, or if you want only the command.
- **About 1.5 GB of disk space** for the prover.

The prover works on x86-64 processors. On a Mac with an Apple chip, Docker has to imitate one, and nobody has tried that yet. There is an experimental build for you to try, and [Check Setup](#start-with-vs-code) tells you whether it works.

## With VS Code

Download the VSIX for your machine from [the latest release](https://github.com/querygraph/rox/releases/latest). Its name ends in one of these:

| File | For |
|---|---|
| `darwin-x64.vsix` | Intel Macs |
| `linux-x64.vsix` | x86-64 Linux |
| `darwin-arm64.vsix` | Apple chips: experimental, untested |

In VS Code, open the Extensions view, choose **Install from VSIX…** in its **…** menu, and pick the file. The `rox` command is inside, so there is nothing more to install.

If you already have Rox, get the latest version the same way. Version 0.2.0 can say "safe" or "never panics" when that is wrong, so check again what it told you.

## With only the command

```sh
cargo install --git https://github.com/querygraph/rox rox
rox setup
```

The first line builds the latest source. Run it again with `--force` to update.

`rox setup` downloads the prover once, 158 MB, and checks that it is the right file. Docker unpacks it. Then Rox has it prove one small function, to see whether that works on your machine. From then on, checking a file needs no network.

# Start with VS Code

1. Open the Command Palette and run **Rox: Check Setup**. The first time, this downloads the prover.
2. Run **Rox: Open an Example**. You get a file with three functions about a tank of water. It is a copy, so do with it what you like.
3. Click **Rox: Verify** above `percent`.

`percent` multiplies the level by 100 before it divides. With a large tank, that overflows. Rox puts the reason at that line.

Now click **Verify** above `fill`. It gets a tick. It uses `saturating_add` and `min`, and neither can panic.

**Rox: Verify Every Function in This File** lists all the functions, each with its verdict. Click one to go there.

## What the editor reads

Rox reads what is on your screen, saved or not. It never changes your file. When you edit a function, its verdict goes away, because it was about the old text. If you undo the edit, it can come back at once, since Rox remembers what it proved about that text.

# Read a verdict

| Rox says | It means |
|---|---|
| safe | Proved: no undefined behavior, for callers that keep to the function's types |
| never panics | Proved: it can't panic, and neither can anything that it calls |
| may panic | Rox couldn't prove that it doesn't. The line may still be fine. |
| not confirmed | No proof passed, so Rox claims nothing |
| safe if those set aside are | Rattle couldn't read or prove some other function. Rox took that one to be safe, and checked the rest. |

"May panic" is a question, not an accusation. In `average`, the addition overflows only if the sum passes four billion. You may know that yours never does. Rox doesn't, and says what it is missing.

## See it panic

Ask for an input that shows the panic:

```text
$ rox check --examples first.rs
first.rs
  ! midpoint   safe, panics on `midpoint(1, 0)`
      ran it: attempt to subtract with overflow (line 2)
      line 2: the subtraction may go below zero, when `high < low`
        low + (high - low) / 2
  ✓ swap_ends  safe, never panics
  ! average    safe, panics on `average(&[])`
      ran it: attempt to divide by zero (line 17)
      line 15: the addition may overflow
        sum += *item;
      line 17: may divide by zero
        sum / items.len() as u32
3 functions: 3 safe, 1 never panics. 13 seconds.
This covers Rattle's build of the code, and not rustc's. Running out of stack or memory isn't covered.
```

This **runs your code**, on small, extreme and random values, so Rox does it only if you ask. It also refuses if the crate isn't proved safe, or if it names files, the network or other programs. In VS Code, turn on the setting `rox.examples`.

If Rox finds no input, that proves nothing. It tries a few values, and not all of them.

The same switch tests an `ensures` that isn't proved, on random calls. Rox then shows a call after which the rule is wrong. If it finds none, it says "tested, not proved": the rule may be right, and Rox couldn't prove it.

# Repair it

There are two ways to answer "may panic". You can change the code so that it can't happen, or you can say when it happens. Start with the first.

```rust
pub fn midpoint(low: usize, high: usize) -> usize {
    if high < low {
        return high + (low - high) / 2;
    }
    low + (high - low) / 2
}

pub fn average(items: &[u32]) -> Option<u32> {
    let mut sum: u64 = 0;
    for item in items {
        sum = sum.saturating_add(*item as u64);
    }
    let average = sum.checked_div(items.len() as u64)?;
    u32::try_from(average).ok()
}
```

```text
$ rox check repaired.rs
repaired.rs
  ✓ midpoint  safe, never panics
  ✓ average   safe, never panics
2 functions: 2 safe, 2 never panic. 7 seconds.
This covers Rattle's build of the code, and not rustc's. Running out of stack or memory isn't covered.
```

Look at what the `if` does in `midpoint`. After it, `high` can't be below `low`, and the prover knows that. You don't have to explain it. An `if`, a `match` or an early `return` that you would write anyway is often all the proof that a line needs.

`average` now returns an `Option`. An empty slice has no average, and the type says so.

In a build script or in CI, use the exit status. It is 0 if every function is proved safe and never panics, beyond what its rules say. It is 1 if something isn't proved, and 2 if the check couldn't run.

# Say when it panics

Sometimes a panic is right. `midpoint` with its ends swapped is a mistake by the caller, and you may prefer to hear about it. Then say so, in a comment that starts with `//@`:

```rust
//@ panics only when high < low
pub fn midpoint(low: usize, high: usize) -> usize {
    low + (high - low) / 2
}

pub fn middle(items: &[u8]) -> Option<u8> {
    if items.is_empty() {
        return None;
    }
    let at = midpoint(0, items.len() - 1);
    items.get(at).copied()
}

pub fn between(a: usize, b: usize) -> usize {
    midpoint(a, b)
}
```

`rustc` sees a comment. Rox sees a promise, and holds both sides to it:

```text
$ rox check rule.rs
rule.rs
  ✓ midpoint  safe, panics only when high < low
  ✓ middle    safe, never panics
  ! between   safe, may panic
      line 15: calls `midpoint`, which panics only when high < low
        midpoint(a, b)
3 functions: 3 safe, 1 never panics, 1 of 1 rules proved. 14 seconds.
This covers Rattle's build of the code, and not rustc's. Running out of stack or memory isn't covered.
```

`midpoint` keeps its promise. `middle` passes 0 as the lower end, so it can never meet the condition, and gets its tick. `between` hands on whatever it is given, so the question is now its own.

That is what the rule buys. The reason moves from inside `midpoint` to the callers who can do something about it.

# When a rule is wrong

```rust
//@ panics only when high <= low
pub fn midpoint(low: usize, high: usize) -> usize {
    low + (high - low) / 2
}

//@ panics only when limit > 100
pub fn left(limit: u8, used: u8) -> u8 {
    limit - used
}
```

Both rules are wrong. Which of them does Rox catch?

```text
$ rox check wrong.rs
wrong.rs
  ✓ midpoint  safe, panics only when high <= low
  ✗ left      safe, but a rule isn't proved
      line 8: the subtraction may go below zero, when `limit < used`
        limit - used
2 functions: 2 safe, 0 never panic, 1 of 2 rules proved. 13 seconds.
This covers Rattle's build of the code, and not rustc's. Running out of stack or memory isn't covered.
```

Only one. The rule on `left` is false, since `left(1, 2)` panics while the limit is far below 100.

The rule on `midpoint` is **true, but too wide**. It says that a panic happens only when `high <= low`, and that is so. But it also lets `midpoint(3, 3)` panic, which never does, and a caller with two equal ends is now warned for nothing.

A proof tells you that the code keeps the rule. It can't tell you that the rule is the one you meant. That part stays with you.

## Approve what you have read

Since the rule is what you have to judge, Rox makes sure that you see it when it changes.

In VS Code, verify the function, read its rule, and choose **Approve this rule**. If somebody later changes `<` to `<=`, the proof still passes, as you just saw. But Rox tells you that this isn't the rule you approved, and shows both. The same happens if the function's signature changes, or a type that the rule is about.

**Export Approved Rules…** writes your approvals to a file that you can commit. A build can then insist on them:

```sh
rox check src/lib.rs --approved rox-approvals.json
```

This fails if a rule is missing or isn't the approved one. The editor never takes an approval from that file, so nobody can approve a rule for you by sending you a change.

# Say what it returns

"Never panics" says nothing about the answer. An `ensures` does:

```rust
pub struct Account {
    pub balance: u64,
}

//@ panics only when account.balance + amount > u64::MAX
//@ ensures new(account).balance == old(account).balance + amount
pub fn deposit(account: &mut Account, amount: u64) {
    account.balance += amount;
}

//@ ensures result ==> new(account).balance + amount == old(account).balance
//@ ensures !result ==> new(account).balance == old(account).balance
pub fn withdraw(account: &mut Account, amount: u64) -> bool {
    if account.balance < amount {
        return false;
    }
    account.balance -= amount;
    true
}
```

- `result` is what the function returns.
- `old(account)` is the account before the call, and `new(account)` is the account after it.
- `==>` means "if the left side holds, so does the right".

Read the two rules of `withdraw` aloud. If it says yes, exactly that amount is gone. If it says no, nothing has changed. Together they leave no third case.

```text
$ rox check account.rs
account.rs
  ✓ deposit   safe, panics only when account.balance + amount > u64::MAX
      proved: ensures new(account).balance == old(account).balance + amount
  ✓ withdraw  safe, never panics
      proved: ensures result ==> new(account).balance + amount == old(account).balance
      proved: ensures !result ==> new(account).balance == old(account).balance
An `ensures` of a function that may panic holds only for a build with `overflow-checks = true`, `debug-assertions = true` and `panic = "abort"`, which Cargo's profiles don't set by themselves.
2 functions: 2 safe, 1 never panics, 4 of 4 rules proved. 7 seconds.
This covers Rattle's build of the code, and not rustc's. Running out of stack or memory isn't covered.
```

Numbers in a rule are exact. `account.balance + amount` is the true sum, even where a `u64` can't hold it. That is why the first rule can compare the sum with `u64::MAX` at all.

For the same reason, Rox doesn't let you subtract unsigned numbers in a rule, where the result could be below zero. Write `new + amount == old` in place of `new == old - amount`.

# Prove a loop

A loop can turn any number of times, so the prover needs to hear what stays true from one turn to the next. That is an **invariant**.

```rust
//@ panics only when items.len() == 0
//@ ensures forall|i| i < items.len() ==> items[i] <= result
pub fn largest(items: &[u32]) -> u32 {
    let mut best = items[0];
    let mut at = 1;
    //@ invariant 1 <= at && at <= items.len()
    //@ invariant forall|i| i < at ==> items[i] <= best
    while at < items.len() {
        if best < items[at] {
            best = items[at];
        }
        at += 1;
    }
    best
}
```

The `ensures` says that no element is larger than the result. `forall|i|` stands for every whole number from 0.

How do you find the second invariant? Ask what is true halfway through. After looking at the first `at` elements, `best` is the largest *of those*. That is the `ensures`, with `at` in place of `items.len()`. When the loop ends, `at` has reached the length, and the one becomes the other. This works for many loops: take what you want at the end, and say it about the part that is done.

```text
$ rox check largest.rs
largest.rs
  ✓ largest  safe, panics only when items.len() == 0
      proved: ensures forall|i| i < items.len() ==> items[i] <= result
      proved: invariant 1 <= at && at <= items.len()
      proved: invariant forall|i| i < at ==> items[i] <= best
An `ensures` of a function that may panic holds only for a build with `overflow-checks = true`, `debug-assertions = true` and `panic = "abort"`, which Cargo's profiles don't set by themselves.
1 function: 1 safe, 0 never panic, 4 of 4 rules proved. 7 seconds.
This covers Rattle's build of the code, and not rustc's. Running out of stack or memory isn't covered.
```

If an invariant is wrong, Rox says which one, and keeps those that hold.

Is the rule complete? Not quite. A function that always returns `u32::MAX` would keep it too. To rule that out, say that the result is one of the elements: `exists|i| i < items.len() && items[i] == result`. Try it, with an invariant to match.

## Does it end?

A function that loops forever never panics and never returns a wrong answer. With `--ends`, Rox asks about that too:

```rust
pub fn digits(mut n: u32) -> u32 {
    let mut count = 1;
    while n >= 10 {
        n /= 10;
        count += 1;
    }
    count
}

pub fn wait(ready: &[bool]) {
    while !ready.first().copied().unwrap_or(false) {}
}
```

```text
$ rox check --ends ends.rs
ends.rs
  ! digits  safe, may panic
      line 5: the addition may overflow, when `count + 1` doesn't fit in `u32`
        count += 1;
  ! wait    safe, never panics, may not end
      line 11: may not end: say what falls on each turn of this loop, as in `//@ decreases high - low`
        while !ready.first().copied().unwrap_or(false) {}
2 functions: 2 safe, 1 never panics. 10 seconds.
This covers Rattle's build of the code, and not rustc's. Running out of stack or memory isn't covered.
```

`wait` spins forever if the first flag is false. With `--ends`, the exclamation mark flags the open termination question. Without that option the tick covers safety and freedom from panics.

`digits` does end, and Rox saw that without help, since `n` falls each time. But it doesn't know that a `u32` has at most ten digits, so it can't rule out that `count` overflows. This is a "may panic" where the line is fine. If you want the tick, `count.saturating_add(1)` gets it.

# Unsafe code

In an `unsafe fn`, you promise the compiler something that it can't check. Most people write that promise in a comment under the word "Safety". With Rox, it can be a rule:

```rust
//@ requires at < items.len()
pub unsafe fn read(items: &[u8], at: usize) -> u8 {
    unsafe { *items.get_unchecked(at) }
}

pub fn first(items: &[u8]) -> u8 {
    if items.is_empty() {
        return 0;
    }
    unsafe { read(items, 0) }
}

pub fn last(items: &[u8]) -> u8 {
    unsafe { read(items, items.len()) }
}
```

`last` has a very common mistake: it reads one past the end. The compiler accepts it, and a test may well pass, since that byte often belongs to something else.

```text
$ rox check unchecked.rs
unchecked.rs
  ! read   safe for callers that meet its `requires` if those set aside are, never panics
      callers: requires at < items.len()
  ! first  safe if those set aside are, never panics
  ✗ last   not proved safe
      line 14: calls `read`, which requires at < items.len(), and that isn't proved here
        unsafe { read(items, items.len()) }
This assumes that `last` is safe, which Rox couldn't confirm.
There is unsafe code in this crate. "Safe" holds only for a build with `overflow-checks = true`, `debug-assertions = true` and `panic = "abort"`, which Cargo's profiles don't set by themselves.
3 functions: 0 safe, 2 safe if those set aside are, 2 never panic. 15 seconds.
This covers Rattle's build of the code, and not rustc's. Running out of stack or memory isn't covered.
```

Why do `read` and `first` lose their ticks, when nothing is wrong with them? Because undefined behavior doesn't stay where it happens. Once `last` reads outside the slice, nothing in the program can be relied on. So Rox says what is true: those two are safe *if `last` is*. Change `items.len()` to a checked position, and all three get their ticks.

`requires` is only for an `unsafe fn`. Safe code may call any other function with any value, so say there when it panics.

# A project with other crates

Point Rox at a folder with a `Cargo.toml`. Here, the crate `shop` uses `till`, from the folder next to it. `till` has one function:

```rust
//@ panics only when price * count > u32::MAX
pub fn total(price: u32, count: u32) -> u32 {
    price * count
}
```

And `shop` calls it twice:

```rust
pub fn dozen(price: u32) -> u32 {
    till::total(price, 12)
}

pub fn stamps(count: u8) -> u32 {
    till::total(120, count as u32)
}
```

```text
$ rox check .
lib.rs
  ! dozen   safe, may panic
      line 2: calls `total`, which panics only when price * count > u32::MAX
        till::total(price, 12)
  ✓ stamps  safe, never panics
Checked together with till 0.1.0.
2 functions: 2 safe, 1 never panics. 14 seconds.
This covers Rattle's build of the code, and not rustc's. Running out of stack or memory isn't covered.
```

`stamps` is fine, because a `u8` is at most 255, and 120 times 255 is far from the limit. Rox worked that out from the type.

For crates from crates.io, Rox uses the versions and features in your lock file. It downloads nothing, so run `cargo fetch` first. It checks each crate that you use before yours. The first time, that can take minutes, and then it is remembered.

## When Rox can't read a crate

Rattle can't read every crate, and it has no procedural macros. `serde`, for one, is out of reach. Rox then leaves out what needs that crate, and checks the rest.

It also leaves out anything that *could* mean something else without that crate, even if that is unlikely. So a verdict that you do get is about your code as you wrote it. The price is that some functions have no verdict at all. Each says which name it is missing.

If a crate's source is open, there is another way:

```sh
rox roxify slab
```

This makes a copy of the exact version that you use, changed so that Rattle can check more of it. An unchecked read becomes a checked one, for example. Rox shows the lines for your `Cargo.toml`, and doesn't edit that file itself. `ROXIFIED.md` in the copy lists every change. Read it, and run your tests, before you rely on the copy.

## Build scripts

Some crates choose their code in a build script. Rox doesn't run those by itself, and says when there is one. With `--build-scripts`, it has Cargo run them, as `cargo build` would, and checks the code that they choose.

# What a tick covers

A proof is about one kind of build:

- An overflow panics.
- `debug_assert!` runs.
- A panic ends the program.

Cargo's `dev` and `release` builds aren't like that. In `release`, an overflow wraps around and `debug_assert!` is left out. In both, a panic unwinds. To run what was proved, put this in the `Cargo.toml` of your program:

```toml
[profile.release]
overflow-checks = true
debug-assertions = true
panic = "abort"
```

Does it matter? It depends on the verdict.

| Verdict | In another build |
|---|---|
| safe, with no `unsafe` code in the crate | Safe Rust has no undefined behavior in any build |
| safe, with `unsafe` code | Can go wrong, if the unsafe code counts on one of the three |
| `ensures` of a function that may panic | Can be false where an overflow wraps |

Rox prints a line about these settings whenever the second or third row applies.

No verdict covers running out of stack or memory. A generic function's "never panics" assumes the same of the methods that its type parameters bring.

# All the rules

| Rule | Goes above | Says |
|---|---|---|
| `//@ panics only when C` | a function | If `C` is false, it doesn't panic |
| `//@ ensures C` | a function | `C` holds whenever it returns |
| `//@ requires C` | an `unsafe fn` | Callers have to see to `C` |
| `//@ invariant C` | a loop | `C` holds each time the loop's condition is tested |
| `//@ decreases N` | a loop | `N` falls on each turn. Only `--ends` reads it. |

In a condition, you can use:

- `&&`, `||`, `!`, `==>` and comparisons
- `+`, `-` and `*`, and division of an unsigned number by one that you write out
- fields, `.len()`, `u8::MAX` and its like
- `v[i]` for an element of a slice, an array or a `Vec` of numbers or `bool`s
- `forall|i| C` and `exists|i| C`, which reach as far as they can, so put brackets around them to end them sooner
- `result`, and `old(x)` and `new(x)` for a `&mut` parameter, in `ensures`

A method in `impl Trait for T` can't have a rule yet.

# All the commands

| Command | Does |
|---|---|
| `rox setup` | Downloads the prover, once, and tries it out |
| `rox check PATH` | Checks an `.rs` file, or a folder with a crate |
| `rox functions PATH` | Lists the functions of a file |
| `rox roxify NAME` | Copies a crate that you use, changed so that Rattle can check more of it |

With `rox check`, you can use these options:

| Option | Does |
|---|---|
| `--examples` | Runs functions that may panic, to find an input that shows it |
| `--ends` | Also says which functions always end |
| `--approved FILE` | Also fails if a rule isn't the approved one |
| `--build-scripts` | Has Cargo run the build scripts first |
| `--json` | Prints a report for other programs |
| `--fresh` | Proves everything again |
| `--minutes N` | Lets each step of a proof take N minutes, and not 5 |

## If something goes wrong

- **"Docker isn't running", or the prover can't start:** start Docker, and then run `rox setup` again.
- **The first check of a project takes long:** Rox is proving the crates that you use. It remembers them.
- **A crate that was fine now has no verdict:** each step of a proof has a time limit. A busy machine can pass it. Close what else is running, and use `--fresh`. A crate with very many `impl`s can need more: try `--minutes 60`. That can also take 30 GB of memory.
- **Anything else:** tell us in [an issue](https://github.com/querygraph/rox/issues), with the output of `rox check --json`. That report names your functions and their lines, so read it before you post it.

# How it works

Rattle checks each function against what the functions it calls promise. So if one breaks its promise, its callers still look fine at first.

Rox therefore starts by assuming that every function is safe and never panics, and asks Rattle for a proof. For each function that fails, it takes the promise back and asks again. It goes on until one build passes with all the promises that are left. Only that build counts, and Rox reports what it proved.

Rattle's proofs are checked by [AnTT](https://github.com/anthropics/rattle), the proof checker that comes with it. Rattle produces the proof, and AnTT decides whether it holds.

The source of Rox is [on GitHub](https://github.com/querygraph/rox), under the Apache 2.0 licence. [ROX.md](https://github.com/querygraph/rox/blob/main/ROX.md) says where the project stands and what comes next.
