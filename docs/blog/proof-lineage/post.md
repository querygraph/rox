# Proof Lineage

![A skier, a robot and an alien follow glowing checkmarks across the snow to a tree whose branches carry a drop of blood and a rattlesnake.](assets/proof-lineage-headboard.png)

I want to click on a test somebody wrote twenty years ago and ask, *What became of you?*

Did you survive the rewrite? Did somebody prove a theorem that covers you? Did the programmer make the proof go through by ruling out the very case that made you worth writing?

Git can tell me who deleted a line. I want to know who took over the promise.

We’re working on a large real-world Rust system on the order of a million lines of code. How can the people who depend on it tell whether a rewrite makes them safer? I’d start with something they already know about the old system.

[Continuous proving](https://firstpair.org/books/continuous-proving/) asks whether our proofs still hold as the code, the dependencies and the tools change. **Proof Lineage** is how we want to follow a promise across those changes, even when the people and the programming language change too.

Let me show you the problem with five seats on a ferry.

## Who gets the last seat?

A family of five walks up the ramp. They take the last five seats. The reservation system should say there are zero left.

```text
reserve(5, 5) = 0
```

In [*The Brattle Ferry*](https://firstpair.org/books/brattle/), the very next test case asks what happens if all 255 seats are free and nobody gets on.

```text
reserve(255, 0) = 255
```

That’s an odd booking. The boarding desk refuses a party of zero. Why keep the test?

One [Blood test](https://github.com/firstpair/brattle/blob/356f2ab2db1cccfebadd8855115e85b9bbce4c04/ferry_tests.blood#L35-L45) already tries **all 65,536 pairs** of seat counts and party sizes. Both are bytes. For each pair, it checks the decision to admit or refuse the party and the number of seats left.

Read the [two functions](https://github.com/firstpair/brattle/blob/356f2ab2db1cccfebadd8855115e85b9bbce4c04/ferry.blood#L11-L26). The test at the desk calls `board`. When the party is empty, `board` says no before calling `reserve`. You could change `reserve` to return zero for every empty party and that exhaustive test would still pass.

Our [odd little test](https://github.com/firstpair/brattle/blob/356f2ab2db1cccfebadd8855115e85b9bbce4c04/ferry_tests.blood#L3-L8) would catch you.

When somebody tells you they tried every input, ask, *Every input to which function?*

## Where a test meets a proof

In the [Rattle version](https://github.com/firstpair/brattle/blob/7bd1b9b4f8ab510e6f611a0776bea06ad39ce8df/examples/rattle/src/lib.rt#L11-L32), `reserve` makes a promise about every pair of bytes for which the party fits.

```text
given    party ≤ free
ensure   seats_left + party = free
```

Before we say a proof covers an old test, ask two questions. **Does the theorem admit the input? Does its conclusion force the answer the test expects?**

Five fits in five. The equation gives us `seats_left + 5 = 5`, so there must be zero seats left.

Zero fits in 255. This time we get `seats_left + 0 = 255`. The theorem covers both examples, including the one the boarding desk never sends through.

Now follow the assumption `party ≤ free`. Inside `reserve`, we get to assume it. At the call from `board`, we owe a proof of it. Rattle checks that the guard supplies it. A new caller, perhaps a group booking service, will owe its own proof.

If a rewrite moves a condition into the fine print of a public API, it has transferred an obligation to the caller. I want to see the difference between *transferred* and *proved*.

## Two records for the same ferry

Open the two public records for `brattle_ferry` 0.1.0 in the Den, our package registry.

The [Blood record](https://den.blood.fast/blood/p/brattle_ferry.html) shows six passing tests and five overflow and bounds checks proved in advance. Two belong to `reserve`. The subtraction fits, and so does the addition in the contract. Blood checks the equation itself at runtime.

Why the distinction? If we always returned zero, adding the party size to zero would be perfectly safe. We’d still give the wrong answer for a party of three with five seats free.

The [Rattle record](https://den.rattle.fast/p/brattle_ferry.html) shows four runs between December 28 and 31, 2026. The Den proved the package again, including the contract and its caller. That’s four observations of the same rule. This evidence applies to Rattle’s build, and [Rattle still has known soundness gaps](https://github.com/querygraph/rox/blob/v0.3.0/README.md#what-the-rust-verdicts-mean).

We followed the examples to the theorem by hand. Proving that the two implementations agree would take another theorem.

## The Den keeps working after you ship

Our package manager, Rat, can [compare the contracts in two releases](https://github.com/querygraph/rat/blob/main/guide/4-versions.md) and tell you why a proposed version number is too small. The version of Rat bundled with [Rox 0.3.0](https://querygraph.ai/rox-030/) also [saves and replays evidence](https://github.com/querygraph/rat/blob/main/tests/claims/ENGINES.md) for individual claims in a project.

Every night the Den proves its Rattle packages again, from scratch, with the newest dependencies each release allows. On December 31, 2026, [all 36 releases passed](https://den.rattle.fast/assets/proving.html). If a proof fails one night and passes the next, the Den keeps both results.

On that same page you can see how much further Rox got with a changed copy of the Rust crate [`hashbrown`](https://den.rattle.fast/c/hashbrown.html). At first, 107 of 691 functions had an answer. By December 31, 615 of 698 did. All 615 depend on the safety of code Rox set aside. The changed copy also leaves out one item from the original public interface.

If I maintain an application that uses that crate, which assumptions reach my code? Was the one item left out the one I called?

## Start before the rewrite

A tool that scans only the new code has no way of finding a test that vanished in the rewrite.

Start with the untouched system. Save the exact revision, dependency versions, build settings, tests and results, including failures. Where the old build won’t run, say what’s missing. Without that starting point we can describe today’s result, but how much we improved remains unknown.

Give each behavior a name that can outlive a function, a file and a language. Ours might be `ferry.reserve.exact_fit`. Link it to the particular assertion in that revision. One test can contain half a dozen promises.

In the view we’re designing, the old Rust sits in the middle. On one side you can open a Blood package, a *drop*. On the other you can open a Rust crate adapted for checking with Rattle, a *roxie*, or a native Rattle package. Pick a behavior in the middle and ask what each rewrite kept, added, restricted or dropped.

Suppose the old booking code calls a ticket printer deep inside a library. A Blood rewrite could make that effect explicit by declaring that the function needs a printer. In a test we could supply one that records every request. Then we could model two clerks, one printer jam and one retry. We could explore every order of events in that model to check that a reprint never takes a second seat.

Does the booking service the clerks use actually follow that model? Keep that question open until we’ve checked it too.

## How to keep the history

We’ve started writing down decisions while people still remember why they made them. Our design keeps three records.

**The author records intent.** In a private file called `provenance.jsonl`, append one decision per line. Point from the exact assertion in the old revision to the new test, contract or theorem. Explain what it covers and what it leaves out. A dropped test gets a line too. Corrections get new lines so the original reason survives.

**The tools record evidence.** Keep each report intact. Save hashes of the source, compiler, prover and dependencies. Link to the exact statement, assumptions, bounds and result inside the report. A package can have hundreds of them.

**A reviewer records a decision.** Keep the names of the people who accepted the link and approved the rule, together with the revision and assumptions they read. Retiring the test is a separate decision. Even with a proof, I may want to run that example through the very executable we ship.

Rox already lets you review a changed statement side by side with the approved one in VS Code. A team can [require that approval in CI](https://github.com/querygraph/rox/blob/v0.3.0/GUIDE.md#give-the-agent-a-boundary) against a protected copy.

Our design has Rat reconstruct the history locally from those records. A person in Rox and an agent at the command line could follow an answer to the same source lines. The Den would add a timeline for each public claim to its signed release history. Only records cleared for publication would appear there.

## The day all the proofs passed

Imagine a later ferry release. Somebody changes a single character in the condition on `reserve`.

```diff
- party ≤ free
+ party < free
```

The new theorem can be perfectly true. It says nothing about the 256 pairs in which the two bytes are equal. Our family of five is among them. The old boarding desk can no longer establish the new condition for every party it admits.

Now suppose the programmer updates the desk, its contract and the tests to require one spare seat. Every proof passes. The family of five is still on the dock.

Here’s how I’d want the Den to tell that imaginary history.

```text
First release    Exact fit tested.
Rewrite          Proved. Test kept.
New compiler     Check timed out.
Next run         Proof restored.
New rule         Proved. Exact fit lost.
```

The timeout leaves us uncertain. The next run restores evidence for a guarantee we already had. The new rule costs us that guarantee. Select the loss and you should see the original test, both conditions and the callers affected.

A thousand new proofs elsewhere can’t get this family on the boat.

Perhaps the operator needs a spare seat for a new crew member. That’s a decision for the operator. If selling the last seat was a requirement, hold the release for review. Let the record say when the policy changed, why, and who agreed.

## How will we know we’re safer?

I’d like to sit down with the person who has kept a system running for twenty years and ask for the three bugs they most fear seeing again.

For each one, show me the test that reproduced it. If we can now rule out a whole class of such failures, show me the proof, the assumptions it depends on and the last time we checked the build we intend to ship. If all we have is a passing example, say so.

Here’s a release note I’d like to be able to write for our imaginary ferry operator.

> We used to rely on the clerk to notice when a party was too large. Now the desk refuses every oversized party and leaves the seat count unchanged. Here’s the proof. Here’s the test on the terminal we ship. We still assume that one desk at a time sells seats.

Then one day the operator opens a second desk.

*Which guarantees depend on that last sentence?* I want an agent to follow the links in minutes and bring the affected code, tests and proofs to the people responsible.

A legacy system is often the last place an organization has written down what it learned the hard way. When the person who wrote that test retires, the next maintainer ought to be able to click on it and find out why it mattered and what protects us now.
