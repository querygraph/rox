//! A certificate generator, outside the trust boundary of the AnTT theorem.
//! Each edge of the ordered decision diagram denotes an AnTT bit expression.
//! Each rewrite gets a path from the old expression to the new one. In particular,
//! *none* of this module's decisions (including variable order, merging equal
//! subgraphs, or deciding that a goal is true) need to be trusted by the kernels.
use anyhow::{Result, ensure};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::fmt::Write;
use std::hash::{Hash, Hasher};

pub type Id = usize;
pub const OFF: Id = 0;
pub const ON: Id = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct Input {
    bit: u8, // Interleave operands. Comparisons usually want the high end first.
    arg: u16,
    width: u8,
    tag: bool, // Which variant an enum has comes before any of its data.
}

/// One element of an input that is a function from indexes to words.
#[derive(Clone, Debug)]
pub struct Read {
    /// The input, by its number.
    pub of: usize,
    pub index: Vec<Vec<Id>>,
    pub bits: Vec<Id>,
    /// The element as a closed term of AnTT.
    pub text: String,
}

#[derive(Debug)]
pub struct Unrelated;

impl std::fmt::Display for Unrelated {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Box can't relate two elements that may have the same index")
    }
}
impl std::error::Error for Unrelated {}

/// Results of comparisons, and bits, for which the goal is not shown. They may well be impossible together.
#[derive(Debug)]
struct Case(HashMap<(u16, u8), bool>);

impl std::fmt::Display for Case {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "the results of the comparisons alone don't show it")
    }
}
impl std::error::Error for Case {}

/// The order in which a diagram tests the bits.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Order {
    high: bool,
    /// One group of words after another. The states of words that never meet would multiply otherwise.
    apart: bool,
    /// Take the result of each comparison as one bit that can be anything.
    cut: bool,
    /// The goal is a lemma about a few of the comparisons, so these count with all their bits.
    open: bool,
}

/// Some input makes the goal false, so there is no proof. It can give two elements at one index, so it is no counterexample.
#[derive(Debug)]
pub struct Wrong;

impl std::fmt::Display for Wrong {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "the claim fails for some values")
    }
}
impl std::error::Error for Wrong {}

type Known = HashMap<u16, (u64, u64)>;

/// Another function has other inputs.
pub fn forget() {
    PAST.with_borrow_mut(VecDeque::clear);
}

/// How often to try 64 inputs at once.
const TRIALS: u64 = 12;

/// Reads have the numbers after those of the plain inputs.
const READS: usize = 1 << 12;
/// From here on an input stands for the result of a comparison.
const CUT: u16 = 1 << 15;
/// The most bindings for a guess of a proof that only looks at the results of comparisons. It is tried first.
const BRIEF: usize = 6_000;
/// How many lemmas about its comparisons one proof can use, and the most bindings for the proof of each.
const LEMMAS: usize = 16;
const LEMMA: usize = 3_000;
/// How many proofs to try for sets of one to four parts of a case, and how many times 64 inputs choose these sets.
const TRIES: usize = 6;
const SAMPLES: u64 = 40;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Gate {
    Input(Input),
    Select([Id; 3]),
    /// A bit that an earlier theorem proves to be on, by its place in `facts`.
    Known(u16),
}

/// The most bindings of a proof. A proof of one path, or of everything as the last thing to try, can have more.
const PROOF: usize = 12_000;
const PATH: usize = 48_000;
/// The most bindings of a search for a counterexample alone, and of one that nobody will see.
const COUNTER: usize = 400_000;
const GLANCE: usize = 20_000;

thread_local! {
    /// The bindings left for a search over many proofs. Unlike a clock, this stops at the same place on every machine.
    static LEFT: Cell<Option<usize>> = const { Cell::new(None) };
    /// The searches that needed more bindings than they had, by the gates below the goal and the order.
    static VAIN: RefCell<HashMap<(u128, Order), usize>> = RefCell::new(HashMap::new());
    /// The latest inputs that made a goal false, as the known bits of each word and their values.
    static PAST: RefCell<VecDeque<Known>> = const { RefCell::new(VecDeque::new()) };
    static QUICK: Cell<bool> = const { Cell::new(false) };
    static SEEK: Cell<usize> = const { Cell::new(COUNTER) };
}

/// Count work against the limit, if there is one.
pub fn spend(work: usize) -> Result<()> {
    if let Some(left) = LEFT.get() {
        LEFT.set(Some(left.saturating_sub(work)));
        ensure!(left > work, "the search exceeded its limit");
    }
    Ok(())
}

/// Ask only whether there is a proof. A counterexample that takes long to find would help nobody here.
pub fn glance<T>(ask: impl FnOnce() -> T) -> T {
    let old = SEEK.replace(GLANCE);
    let found = ask();
    SEEK.set(old);
    found
}

/// Look for a counterexample as long as in a report. Here the answer depends on one.
pub fn seek<T>(ask: impl FnOnce() -> T) -> T {
    let old = SEEK.replace(COUNTER);
    let found = ask();
    SEEK.set(old);
    found
}

/// Ask only for proofs, where an open answer counts the same as a wrong guess.
pub fn hunch<T>(ask: impl FnOnce() -> T) -> T {
    quick(|| {
        let old = SEEK.replace(0);
        let found = ask();
        SEEK.set(old);
        found
    })
}

/// Whether this is only about a guess.
pub fn guessing() -> bool {
    QUICK.get()
}

/// Ask about a guess, of which there are many. It gets the smaller limit for each path too.
pub fn quick<T>(ask: impl FnOnce() -> T) -> T {
    let old = QUICK.replace(true);
    let found = glance(ask);
    QUICK.set(old);
    found
}

/// Run a search that gives up its proofs after this many bindings in all. Says also whether it did.
pub fn limited<T>(bindings: usize, search: impl FnOnce() -> T) -> (T, bool) {
    let old = LEFT.replace(Some(bindings));
    let found = search();
    (found, LEFT.replace(old) == Some(0))
}

#[derive(Clone, Default)]
pub struct Circuit {
    gates: Vec<Gate>,
    interned: HashMap<Gate, Id>,
    /// For each gate an input that its value comes from, and for inputs that met in an operation another of their group.
    from: Vec<Option<u16>>,
    groups: HashMap<u16, u16>,
    pub reads: Vec<Read>,
    /// The results of comparisons.
    cuts: Vec<Id>,
    /// Those that the present lemma is about.
    open: Vec<Id>,
    facts: Vec<String>,
    /// The local names around the present expression, with their types and values.
    pub locals: Vec<(String, u8, String)>,
    /// Take the result of a large multiplication for any word, as if it were read from somewhere.
    pub opaque: bool,
    pub products: usize,
    /// The elements that the code reads: the sequence by its numbers, and the index. First they are collected, then used.
    pub meeting: Option<Vec<Met>>,
    /// The sequences with a condition on every element.
    pub about: Vec<Vec<Option<usize>>>,
    pub items: Vec<Met>,
    /// How many of them a clause has used.
    pub used: usize,
    /// The clauses about every element that hold at the present place, the outermost first,
    /// each with the number of values that were known there.
    pub clauses: Vec<(std::rc::Rc<crate::expr::Expr>, usize)>,
}

type Met = (Vec<Option<usize>>, crate::model::Value);

impl Circuit {
    fn add(&mut self, gate: Gate) -> Id {
        if let Some(id) = self.interned.get(&gate) {
            return *id;
        }
        let from = match gate {
            Gate::Input(x) => Some(x.arg),
            // Rather what is chosen than what decides.
            Gate::Select([c, l, h]) => [h, l, c].into_iter().find_map(|i| self.source(i)),
            Gate::Known(_) => None,
        };
        self.gates.push(gate);
        self.from.push(from);
        self.interned.insert(gate, self.gates.len() + 1);
        self.gates.len() + 1
    }

    fn source(&self, i: Id) -> Option<u16> {
        i.checked_sub(2).and_then(|i| self.from[i])
    }

    fn group(&self, mut arg: u16) -> u16 {
        while let Some(next) = self.groups.get(&arg) {
            arg = *next;
        }
        arg
    }

    /// These words are operands of one operation, so a diagram had better test their bits side by side.
    pub fn meet(&mut self, a: &[Id], b: &[Id]) {
        let mut all = a.iter().chain(b).filter_map(|i| self.source(*i)).map(|x| self.group(x)).collect::<Vec<_>>();
        all.sort_unstable();
        all.dedup();
        if let Some((first, rest)) = all.split_first() {
            self.groups.extend(rest.iter().map(|x| (*x, *first)));
        }
    }

    /// A bit that is on for every input, by the theorem that this term proves it with. The kernels check that use.
    pub fn known(&mut self, proof: String) -> Id {
        self.facts.push(proof);
        self.add(Gate::Known((self.facts.len() - 1) as u16))
    }

    pub fn input(&mut self, arg: u16, width: u8) -> Vec<Id> {
        self.bits(arg, width, false)
    }

    pub fn tag(&mut self, arg: u16, width: u8) -> Vec<Id> {
        self.bits(arg, width, true)
    }

    fn bits(&mut self, arg: u16, width: u8, tag: bool) -> Vec<Id> {
        (0..width).map(|bit| self.add(Gate::Input(Input { arg, width, bit, tag }))).collect()
    }

    /// The same index gives the same element. The index can use local names, so the text closes it.
    pub fn read(&mut self, of: usize, index: Vec<Vec<Id>>, text: impl FnOnce(&Self) -> String, width: u8, tag: bool) -> Result<Vec<Id>> {
        let at = if let Some(at) = self.reads.iter().position(|r| r.of == of && r.index == index) {
            at
        } else {
            ensure!(self.reads.len() < READS, "the function reads too many elements");
            let text = text(self);
            let bits = self.bits((READS + self.reads.len()) as u16, width, tag);
            self.reads.push(Read { of, index, bits, text });
            self.reads.len() - 1
        };
        Ok(self.reads[at].bits.clone())
    }

    fn name(&self, x: Input) -> String {
        if x.arg >= CUT {
            return format!("c{}", self.cuts[usize::from(x.arg - CUT)]);
        }
        let whole = match usize::from(x.arg).checked_sub(READS) {
            Some(at) => format!("({})", self.reads[at].text),
            None => format!("x{}", x.arg),
        };
        crate::word::path(whole, x.width, x.bit, 1)
    }

    /// An input that makes the goal false, with equal elements at equal indexes.
    /// The search treats two reads as independent, so its own answer can be impossible.
    fn settle(&self, root: Id, chosen: &HashMap<(u16, u8), bool>, nargs: usize) -> Option<(Vec<u64>, Tables)> {
        let mut scalars = vec![0u64; nargs];
        let mut wanted = vec![None::<u64>; self.reads.len()];
        for (&(arg, bit), &on) in chosen {
            let arg = usize::from(arg);
            match arg.checked_sub(READS) {
                Some(at) => *wanted[at].get_or_insert(0) |= u64::from(on) << bit,
                None => scalars[arg] |= u64::from(on) << bit,
            }
        }
        // An index can depend on an element, so the tables take a few rounds. Only exact tables decide.
        let mut tables = Tables::new();
        for _ in 0..8 {
            let mut seen = Tables::new();
            let mut values = vec![false; self.gates.len() + 2];
            values[ON] = true;
            // The gates of an index come before those of the element.
            for (i, gate) in self.gates.iter().enumerate() {
                values[i + 2] = match gate {
                    Gate::Known(_) => true,
                    Gate::Select([b, l, h]) => values[if values[*b] { *h } else { *l }],
                    Gate::Input(x) => {
                        let word = if let Some(at) = usize::from(x.arg).checked_sub(READS) {
                            let r = &self.reads[at];
                            let number = |w: &Vec<Id>| w.iter().enumerate().fold(0, |n, (i, id)| n | (u64::from(values[*id]) << i));
                            let key = (r.of, r.index.iter().map(number).collect());
                            let now = tables.get(&key).copied().unwrap_or(0);
                            let entry = seen.entry(key).or_insert(0);
                            if *entry == 0 {
                                *entry = wanted[at].unwrap_or(0);
                            }
                            now
                        } else {
                            scalars[usize::from(x.arg)]
                        };
                        (word >> x.bit) & 1 == 1
                    }
                };
            }
            if !values[root] {
                for (key, _) in seen {
                    tables.entry(key).or_insert(0);
                }
                return Some((scalars, tables));
            }
            let before = tables.len();
            for (key, value) in seen {
                if value != 0 {
                    tables.entry(key).or_insert(value);
                }
            }
            if tables.len() == before {
                return None;
            }
        }
        None
    }

    /// The value of every gate for these arguments.
    pub fn values(&self, scalars: &[u64], tables: &Tables) -> Vec<bool> {
        let mut values = vec![false; self.gates.len() + 2];
        values[ON] = true;
        for (i, gate) in self.gates.iter().enumerate() {
            values[i + 2] = match gate {
                Gate::Known(_) => true,
                Gate::Select([b, l, h]) => values[if values[*b] { *h } else { *l }],
                Gate::Input(x) => {
                    let word = if let Some(at) = usize::from(x.arg).checked_sub(READS) {
                        let r = &self.reads[at];
                        let number = |w: &Vec<Id>| w.iter().enumerate().fold(0, |n, (i, id)| n | (u64::from(values[*id]) << i));
                        tables.get(&(r.of, r.index.iter().map(number).collect())).copied().unwrap_or(0)
                    } else {
                        scalars[usize::from(x.arg)]
                    };
                    (word >> x.bit) & 1 == 1
                }
            };
        }
        values
    }

    pub fn sel(&mut self, b: Id, l: Id, h: Id) -> Id {
        match b {
            OFF => l,
            ON => h,
            _ => self.add(Gate::Select([b, l, h])),
        }
    }

    /// This is the result of a comparison. Many proofs only need that it is the same one elsewhere.
    pub fn compared(&mut self, i: Id) {
        if i > ON && matches!(self.gates[i - 2], Gate::Select(_)) && self.cuts.len() < usize::from(CUT) && !self.cuts.contains(&i) {
            self.cuts.push(i);
        }
    }

    pub fn inv(&mut self, x: Id) -> Id {
        self.sel(x, ON, OFF)
    }
    pub fn and(&mut self, x: Id, y: Id) -> Id {
        self.sel(y, OFF, x)
    }
    pub fn or(&mut self, x: Id, y: Id) -> Id {
        self.sel(y, x, ON)
    }
    pub fn xor(&mut self, x: Id, y: Id) -> Id {
        let e = self.inv(x);
        self.sel(y, x, e)
    }
    pub fn eq(&mut self, x: Id, y: Id) -> Id {
        let e = self.inv(x);
        self.sel(y, e, x)
    }

    /// Whether one of a few hundred inputs makes the goal false. Most wrong guesses fail here, long before a diagram shows it.
    fn fails(&self, root: Id) -> Result<bool> {
        Ok(self.refute(root, TRIALS)?.is_some())
    }

    /// Whether an input makes the goal false, by trying some. It counts only if it can exist, with one element at each index.
    pub fn example(&self, root: Id, nargs: usize) -> Result<Option<(Vec<u64>, Tables)>> {
        let found = self.refute(root, 100 * TRIALS)?;
        Ok(found.and_then(|chosen| self.settle(root, &chosen, nargs)))
    }

    /// Whether some input makes the goal false where all elements of each sequence are the same. Such an input always exists.
    /// `admits` relies on three things here: it adds the element at 0 of each sequence with a clause, a clause tests only the element
    /// and never its position, and `opaque` is set later, so no invented product is part of an example.
    pub fn uniform(&self, root: Id) -> Result<bool> {
        let mut found = false;
        self.sample(&self.used(root), 100 * TRIALS, true, |values, _| {
            found = values[root] != u64::MAX;
            found
        })?;
        Ok(found)
    }

    /// The bits of an input that makes the goal false.
    fn refute(&self, root: Id, trials: u64) -> Result<Option<HashMap<(u16, u8), bool>>> {
        let mut found = None;
        self.sample(&self.used(root), trials, false, |values, words| {
            if values[root] == u64::MAX {
                return false;
            }
            let lane = (!values[root]).trailing_zeros();
            let bits = words.iter().flat_map(|(arg, w)| (0..64).map(move |bit| ((*arg, bit), (w[lane as usize] >> bit) & 1 == 1)));
            let live =
                self.gates.iter().filter_map(|g| if let Gate::Input(x) = g { Some((x.arg, x.bit)) } else { None }).collect::<std::collections::HashSet<_>>();
            found = Some(bits.filter(|(at, _)| live.contains(at)).collect());
            true
        })?;
        Ok(found)
    }

    /// Give the gates values for some inputs, 64 at a time, until there are enough. With `uniform` a sequence has one value for all its elements.
    fn sample(&self, used: &[bool], trials: u64, uniform: bool, mut enough: impl FnMut(&[u64], &HashMap<u16, [u64; 64]>) -> bool) -> Result<()> {
        spend(used.iter().filter(|u| **u).count() / 16)?;
        let mut seed = 0x9e37_79b9_7f4a_7c15u64;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        // The first read of the same word of the same sequence.
        let one = self.reads.iter().map(|r| self.reads.iter().position(|first| first.of == r.of).unwrap_or(0)).collect::<Vec<_>>();
        let place = |arg: u16| usize::from(arg).checked_sub(READS).filter(|_| uniform).map_or(arg, |at| (READS + one[at]) as u16);
        let past = PAST.with_borrow(|p| p.iter().cloned().collect::<Vec<_>>());
        let mut values = vec![0u64; self.gates.len() + 2];
        values[ON] = u64::MAX;
        for trial in 0..=trials {
            // What refuted one guess often refutes the next.
            let again = trial == 0;
            if again && (past.is_empty() || uniform) {
                continue;
            }
            // Lengths, counts and indexes matter most where they are close to each other or to an end of their range.
            let near: [u64; 64] = std::array::from_fn(|_| next() >> (next() % 64));
            let mut words: HashMap<u16, [u64; 64]> = HashMap::new();
            for (i, gate) in self.gates.iter().enumerate().filter(|(i, _)| used[i + 2]) {
                values[i + 2] = match *gate {
                    Gate::Known(_) => u64::MAX,
                    Gate::Select([b, l, h]) => values[b] & values[h] | !values[b] & values[l],
                    Gate::Input(x) => {
                        let lanes = words.entry(place(x.arg)).or_insert_with(|| {
                            std::array::from_fn(|lane| {
                                let r = next();
                                if again {
                                    let (bits, word) = past[lane % past.len()].get(&x.arg).copied().unwrap_or_default();
                                    return word | if lane < 32 { 0 } else { r & !bits };
                                }
                                match r % 8 {
                                    0 => 0,
                                    1 => (r >> 8) % 4,
                                    2 => (r >> 8) % 40,
                                    3 | 4 => near[lane],
                                    5 => near[lane].wrapping_add((r >> 8) % 5).wrapping_sub(2),
                                    6 => u64::MAX.wrapping_sub((r >> 8) % 4),
                                    _ => next(),
                                }
                            })
                        });
                        lanes.iter().enumerate().fold(0, |all, (lane, w)| all | ((w >> x.bit) & 1) << lane)
                    }
                };
            }
            if enough(&values, &words) {
                break;
            }
        }
        Ok(())
    }

    /// Which gates this one depends on.
    fn used(&self, root: Id) -> Vec<bool> {
        let mut used = vec![false; self.gates.len() + 2];
        used[root] = true;
        for (i, g) in self.gates.iter().enumerate().rev() {
            if used[i + 2]
                && let Gate::Select(a) = g
            {
                for x in a {
                    used[*x] = true;
                }
            }
        }
        used
    }

    /// The gates that the goal depends on if each comparison counts as an input, and those that the comparisons depend on.
    fn above(&self, root: Id, open: bool, leaf: &mut [Option<Input>]) -> (Vec<bool>, Vec<bool>) {
        // A fact is known by its proof only, so nothing says what it is a fact about.
        let mut facts = vec![false; leaf.len()];
        for (i, g) in self.gates.iter().enumerate() {
            facts[i + 2] = match g {
                Gate::Select(a) => a.iter().any(|x| facts[*x]),
                Gate::Known(_) => true,
                Gate::Input(_) => false,
            };
        }
        for (k, &i) in self.cuts.iter().enumerate().filter(|(_, i)| **i != root && !facts[**i] && !(open && self.open.contains(i))) {
            leaf[i] = Some(Input { bit: 0, arg: CUT + k as u16, width: 1, tag: true });
        }
        let (mut used, mut inside) = (vec![false; leaf.len()], vec![false; leaf.len()]);
        used[root] = true;
        for (i, g) in self.gates.iter().enumerate().rev() {
            let n = i + 2;
            inside[n] |= used[n] && leaf[n].is_some();
            if let Gate::Select(a) = g {
                for x in a {
                    used[*x] |= used[n] && leaf[n].is_none();
                    inside[*x] |= inside[n];
                }
            }
        }
        (used, inside)
    }

    /// Produce a proof term of `Same goal on`, or exhibit a falsifying input.
    pub fn certify(&self, root: Id, nargs: usize) -> Result<Certificate> {
        self.certify_within(root, nargs, PROOF)
    }

    pub fn certify_path(&self, root: Id, nargs: usize) -> Result<Certificate> {
        self.certify_within(root, nargs, if QUICK.get() { PROOF } else { PATH })
    }

    fn certify_within(&self, root: Id, nargs: usize, budget: usize) -> Result<Certificate> {
        // In a report a counterexample has to follow, but a search only asks whether there is a proof.
        if SEEK.get() != COUNTER {
            ensure!(!self.fails(root)?, Wrong);
        }
        let found = self.certify_free(root, nargs, budget);
        let Err(why) = found else { return found };
        // Without work left this search would find nothing.
        spend(1)?;
        if SEEK.get() == 0 {
            return Err(why);
        }
        // Look again for a counterexample alone, among inputs where equal indexes have equal elements.
        let mut related = self.clone();
        let mut goal = root;
        let pairs = (0..self.reads.len()).flat_map(|j| (0..j).map(move |i| (i, j)));
        for (i, j) in pairs.filter(|(i, j)| self.reads[*i].of == self.reads[*j].of).take(256) {
            spend(8)?;
            let (x, y) = (self.reads[i].bits.clone(), self.reads[j].bits.clone());
            let indexes = self.reads[i].index.iter().flatten().zip(self.reads[j].index.iter().flatten());
            let together = indexes.fold(ON, |all, (a, b)| {
                let same = related.eq(*a, *b);
                related.and(all, same)
            });
            let equal = x.into_iter().zip(y).fold(ON, |all, (a, b)| {
                let same = related.eq(a, b);
                related.and(all, same)
            });
            let differs = related.inv(equal);
            let conflict = related.and(together, differs);
            goal = related.or(goal, conflict);
        }
        match [true, false].into_iter().find_map(|high| related.search(goal, nargs, Order { high, apart: false, cut: false, open: false }, SEEK.get()).ok()) {
            Some(found) if found.answer.is_err() => Ok(found),
            // A proof of this goal says nothing about the one that was asked.
            _ => Err(why),
        }
    }

    fn certify_free(&self, root: Id, nargs: usize, budget: usize) -> Result<Certificate> {
        if self.cuts.len() > 1 {
            if let Ok(found) = self.compare(root, nargs, if QUICK.get() { budget.min(BRIEF) } else { budget }) {
                return Ok(found);
            }
            spend(1)?;
        }
        match self.certify_order(root, nargs, false, budget) {
            // Most guesses are wrong, and a second look at each would take all the work there is.
            Err(why) if !QUICK.get() && self.several() => {
                spend(1)?;
                self.certify_order(root, nargs, true, budget).map_err(|_| why)
            }
            found => found,
        }
    }

    /// Prove the goal from the results of comparisons. Where they leave a case that cannot be, such as `a < b`, `b < c` and not `a < c`,
    /// a lemma rules it out. The proof of the lemma looks at the bits, but only at those of these comparisons.
    fn compare(&self, root: Id, nargs: usize, budget: usize) -> Result<Certificate> {
        let mut c = self.clone();
        let (mut goals, mut lemmas) = (vec![root], vec![]);
        loop {
            let goal = goals[goals.len() - 1];
            let case = match c.search(goal, nargs, Order { high: true, apart: false, cut: true, open: false }, budget) {
                Ok(found) => return Ok(c.combine(&goals, lemmas, found)),
                Err(why) => why.downcast::<Case>()?.0,
            };
            ensure!(lemmas.len() < LEMMAS, "the proof needs too many facts about its comparisons");
            // Such a bit has a proof but no term here, and a lemma needs the goal as a term.
            let used = c.used(root);
            ensure!(!c.gates.iter().enumerate().any(|(i, g)| used[i + 2] && matches!(g, Gate::Known(_))), Unrelated);
            let (lemma, proof) = c.exclude(&case, nargs)?;
            let steps = lemmas.iter().map(|(_, p): &(Id, Certificate)| p.steps).sum::<usize>() + proof.steps;
            ensure!(steps <= PATH, "the proof is too large");
            goals.push(c.sel(lemma, ON, goal));
            lemmas.push((lemma, proof));
        }
    }

    /// A goal that says that a few parts of this case cannot be together, and its proof.
    fn exclude(&mut self, case: &HashMap<(u16, u8), bool>, nargs: usize) -> Result<(Id, Certificate)> {
        // Each comparison is a part, and so is each bit, or a whole word if the case has much of it.
        let mut words = BTreeMap::<_, Vec<_>>::new();
        for (&(arg, bit), &on) in case {
            let id = if arg >= CUT {
                self.cuts[usize::from(arg - CUT)]
            } else {
                let here = |g: &Gate| matches!(g, Gate::Input(x) if (x.arg, x.bit) == (arg, bit));
                self.gates.iter().position(here).ok_or(Unrelated)? + 2
            };
            words.entry(arg).or_default().push((id, on));
        }
        let mut parts =
            words.into_values().flat_map(|bits| if bits.len() > 4 { vec![bits] } else { bits.into_iter().map(|b| vec![b]).collect() }).collect::<Vec<_>>();
        parts.iter_mut().for_each(|bits| bits.sort_unstable());
        parts.sort_unstable();
        let mut used = vec![false; self.gates.len() + 2];
        for (id, _) in parts.iter().flatten() {
            used.iter_mut().zip(self.used(*id)).for_each(|(all, one)| *all |= one);
        }
        // For which of some inputs each part is as in the case.
        let mut held = vec![vec![]; parts.len()];
        self.sample(&used, SAMPLES, false, |values, _| {
            for (bits, held) in parts.iter().zip(&mut held) {
                held.push(bits.iter().fold(u64::MAX, |all, (id, on)| all & if *on { values[*id] } else { !values[*id] }));
            }
            false
        })?;
        let meet = |a: &[u64], b: &[u64]| a.iter().zip(b).map(|(a, b)| a & b).collect::<Vec<_>>();
        let count = |a: &[u64]| a.iter().map(|a| a.count_ones()).sum::<u32>();
        // Sets of parts that no input had together, though it had all but one of them. The more inputs had those, the more this says.
        let mut sets = vec![(vec![], vec![u64::MAX; held.first().map_or(0, Vec::len)])];
        let (mut tries, mut hard) = (0, vec![]);
        for _ in 0..4 {
            let (mut never, mut larger) = (vec![], vec![]);
            for (set, had) in &sets {
                for (i, one) in held.iter().enumerate().skip(set.last().map_or(0, |last| last + 1)) {
                    let both = meet(had, one);
                    let set = set.iter().copied().chain([i]).collect::<Vec<_>>();
                    if count(&both) > 0 {
                        larger.push((set, both));
                        continue;
                    }
                    let without = |out: usize| set.iter().filter(|i| **i != out).fold(vec![u64::MAX; one.len()], |all, i| meet(&all, &held[*i]));
                    let least = set.iter().map(|out| count(&without(*out))).min().unwrap_or(0);
                    if least > 0 {
                        never.push((least, set));
                    }
                }
            }
            never.sort_by(|a, b| b.cmp(a));
            for (_, set) in never.iter().take(TRIES) {
                tries += 1;
                spend(tries)?;
                let few = set.iter().flat_map(|i| parts[*i].iter().copied()).collect::<Vec<_>>();
                if let Ok(found) = self.never(&few, nargs, LEMMA) {
                    return Ok(found);
                }
            }
            hard.extend(never.into_iter().take(1));
            sets = larger;
        }
        // Some facts take many steps, such as that the middle of a range is in it.
        for (_, set) in hard {
            let few = set.iter().flat_map(|i| parts[*i].iter().copied()).collect::<Vec<_>>();
            if let Ok(found) = self.never(&few, nargs, PROOF) {
                return Ok(found);
            }
        }
        Err(Unrelated.into())
    }

    fn never(&mut self, parts: &[(Id, bool)], nargs: usize, budget: usize) -> Result<(Id, Certificate)> {
        let goal = parts.iter().fold(OFF, |any, &(id, on)| {
            let other = if on { self.inv(id) } else { id };
            self.or(any, other)
        });
        ensure!(goal > ON, Wrong);
        // What they compare can depend on other comparisons, such as which table an element is from. Their results are enough for most lemmas.
        let below = parts.iter().map(|(id, _)| (*id, self.used(*id))).collect::<Vec<_>>();
        self.open = parts.iter().map(|(id, _)| *id).filter(|id| !below.iter().any(|(other, used)| other != id && used[*id])).collect();
        let used = self.used(goal);
        if self.cuts.iter().any(|id| used[*id] && !self.open.contains(id)) {
            for high in [true, false] {
                if let Ok(proof) = self.search(goal, nargs, Order { high, apart: false, cut: true, open: true }, budget) {
                    return Ok((goal, proof));
                }
            }
        }
        for high in [true, false] {
            if let Ok(proof) = self.search(goal, nargs, Order { high, apart: false, cut: false, open: false }, budget) {
                ensure!(proof.answer.is_ok(), Wrong);
                return Ok((goal, proof));
            }
        }
        Err(Unrelated.into())
    }

    /// Each goal but the first is the one before it if a lemma holds. So with the lemmas, the last shows the first.
    fn combine(&self, goals: &[Id], lemmas: Vec<(Id, Certificate)>, last: Certificate) -> Certificate {
        if lemmas.is_empty() || SEEK.get() != COUNTER {
            return last;
        }
        let Certificate { mut nodes, mut steps, answer, tables } = last;
        let answer = answer.map(|mut proof| {
            let used = self.used(goals[goals.len() - 1]);
            let mut script = String::new();
            for (i, gate) in self.gates.iter().enumerate().filter(|(i, _)| used[i + 2]) {
                if let Gate::Select(args) = *gate {
                    let [b, l, h] = args.map(|j| self.show(j));
                    script.push_str(&format!("  let c{} = sel {b} {l} {h} in\n", i + 2));
                }
            }
            for (i, (lemma, shown)) in lemmas.into_iter().enumerate().rev() {
                (nodes, steps) = (nodes + shown.nodes, steps + shown.steps);
                let (lemma, goal, shown) = (self.show(lemma), self.show(goals[i]), shown.answer.unwrap_or_default());
                proof = format!(
                    "  Word.byTest {lemma} (λ _. {goal})\n    (\n{proof})\n    (progress (\n{shown}) (same {{a = {goal}}}) (same {{a = on}}) (same {{a = on}}))"
                );
            }
            script + &proof
        });
        Certificate { nodes, steps, answer, tables }
    }

    /// The name of a gate, where a proof has defined those that select.
    fn show(&self, i: Id) -> String {
        match i.checked_sub(2).map(|j| &self.gates[j]) {
            Some(Gate::Input(x)) => self.name(*x),
            Some(Gate::Select(_)) => format!("c{i}"),
            Some(Gate::Known(_)) | None => term(i),
        }
    }

    fn several(&self) -> bool {
        let mut groups = self.gates.iter().filter_map(|g| if let Gate::Input(x) = g { Some(self.group(x.arg)) } else { None });
        groups.next().is_some_and(|first| groups.any(|g| g != first))
    }

    /// Start with the high bits, and try the low ones too if that proof is large.
    fn certify_order(&self, root: Id, nargs: usize, apart: bool, budget: usize) -> Result<Certificate> {
        let high = self.search(root, nargs, Order { high: true, apart, cut: false, open: false }, budget);
        if high.as_ref().is_ok_and(|h| h.steps <= 250 || h.answer.is_err()) {
            return high;
        }
        let low = self.search(root, nargs, Order { high: false, apart, cut: false, open: false }, budget);
        match (high, low) {
            (Ok(a), Ok(b)) if b.steps < a.steps => Ok(b),
            (Ok(a), _) => Ok(a),
            (_, result) => result,
        }
    }

    /// The same for two goals only if they have the same gates below them.
    fn shape(&self, root: Id, used: &[bool]) -> u128 {
        let mut place = vec![0; used.len()];
        place[ON] = ON;
        let mut parts = vec![];
        for (i, gate) in self.gates.iter().enumerate().filter(|(i, _)| used[i + 2]) {
            place[i + 2] = parts.len() + 2;
            parts.push(match *gate {
                Gate::Select(a) => Gate::Select(a.map(|x| place[x])),
                Gate::Known(_) => Gate::Known(0),
                input => input,
            });
        }
        let half = |salt: u8| {
            let mut h = std::hash::DefaultHasher::new();
            (salt, place[root], &parts).hash(&mut h);
            u128::from(h.finish())
        };
        half(0) << 64 | half(1)
    }

    fn search(&self, root: Id, nargs: usize, order: Order, budget: usize) -> Result<Certificate> {
        let mut used = self.used(root);
        let key = (self.shape(root, &used), order);
        ensure!(VAIN.with_borrow(|v| v.get(&key).is_none_or(|had| budget > *had)), "the decision diagram exceeded the proof budget");
        let mut out = Diagram {
            circuit: self,
            nodes: vec![],
            shared: HashMap::new(),
            steps: HashMap::new(),
            script: String::new(),
            bindings: 0,
            budget,
            order,
            quiet: SEEK.get() != COUNTER,
            places: HashMap::new(),
        };
        let mut ids = vec![OFF; self.gates.len() + 2];
        ids[ON] = ON;
        let mut named = false;
        let mut leaf = vec![None; if order.cut { used.len() } else { 0 }];
        if order.cut {
            let inside;
            (used, inside) = self.above(root, order.open, &mut leaf);
            for (i, gate) in self.gates.iter().enumerate() {
                if let Some(x) = leaf[i + 2].or(if let Gate::Input(x) = gate { Some(*x) } else { None }) {
                    out.places.entry(x.arg).or_insert(i);
                }
            }
            // A bit that is known by a theorem has no term here, and so nothing above it has one.
            named = !self.gates.iter().enumerate().any(|(i, g)| used[i + 2] && matches!(g, Gate::Known(_)));
            // What is below a comparison needs no proof, but the kernels have to see what it says. The gates above it have names as well,
            // since the checker would write out in full each term that it has to find itself.
            for (i, gate) in self.gates.iter().enumerate().filter(|(i, _)| inside[i + 2] || named && used[i + 2]) {
                if let Gate::Select([b, l, h]) = *gate
                    && !out.quiet
                {
                    let line = format!("  let c{} = sel {} {} {} in\n", i + 2, self.show(b), self.show(l), self.show(h));
                    out.script.push_str(&line);
                }
            }
        }
        for (i, gate) in self.gates.iter().enumerate() {
            let n = i + 2;
            if !used[n] {
                continue;
            }
            let gate = match leaf.get(n) {
                Some(Some(x)) => Gate::Input(*x),
                _ => *gate,
            };
            let (id, proof) = match gate {
                Gate::Known(fact) => (ON, self.facts[usize::from(fact)].clone()),
                Gate::Input(input) => (out.node(input, [OFF, ON]), out.text(|| format!("ident {}", self.name(input)))),
                Gate::Select(args) => {
                    let found = out.reduce(args.map(|j| ids[j]));
                    if out.bindings > budget {
                        VAIN.with_borrow_mut(|v| v.insert(key, budget));
                    }
                    let (result, step) = found?;
                    let show = || {
                        let [p, q, s] = args.map(gate_proof);
                        if !named {
                            return format!("progress {p} {q} {s} {step}");
                        }
                        let [c, l, h] = args.map(|j| self.show(j));
                        format!("progress {{c = {c}}} {{l = {l}}} {{h = {h}}} {p} {q} {s} {step}")
                    };
                    (result, out.text(show))
                }
            };
            ids[n] = id;
            out.bind(&out.text(|| format!("p{n}")), &proof)?;
        }
        let result = ids[root];
        let mut tables = Tables::new();
        let answer = if result == ON {
            out.script.push_str("  ");
            out.script.push_str(&gate_proof(root));
            Ok(out.script)
        } else {
            let mut chosen = HashMap::new();
            let mut pos = result;
            while pos != OFF {
                let (input, [l, h]) = out.nodes[pos - 2];
                chosen.insert((input.arg, input.bit), l == ON);
                pos = if l == ON { h } else { l };
            }
            if order.cut {
                // Two comparisons can depend on each other, so this shows nothing.
                return Err(Case(chosen).into());
            }
            PAST.with_borrow_mut(|p| {
                let mut known = Known::new();
                for (&(arg, bit), &on) in &chosen {
                    let word = known.entry(arg).or_default();
                    word.0 |= 1 << bit;
                    word.1 |= u64::from(on) << bit;
                }
                p.push_front(known);
                p.truncate(32);
            });
            let (values, found) = self.settle(root, &chosen, nargs).ok_or(Unrelated)?;
            tables = found;
            Err(values)
        };
        Ok(Certificate { nodes: out.nodes.len(), steps: out.steps.len(), answer, tables })
    }
}

/// The elements that a counterexample needs, by input and indexes. Every other element is zero.
pub type Tables = BTreeMap<(usize, Vec<u64>), u64>;

#[derive(Debug)]
pub struct Certificate {
    pub tables: Tables,
    pub nodes: usize,
    pub steps: usize,
    pub answer: Result<String, Vec<u64>>,
}

fn gate_proof(i: Id) -> String {
    match i {
        OFF => "(same {a = off})".into(),
        ON => "(same {a = on})".into(),
        _ => format!("p{i}"),
    }
}

fn term(i: Id) -> String {
    match i {
        OFF => "off".into(),
        ON => "on".into(),
        _ => format!("d{i}"),
    }
}

struct Diagram<'a> {
    circuit: &'a Circuit,
    nodes: Vec<(Input, [Id; 2])>,
    shared: HashMap<(Input, [Id; 2]), Id>,
    steps: HashMap<[Id; 3], (Id, usize)>,
    script: String,
    bindings: usize,
    budget: usize,
    order: Order,
    /// Nobody will read the proof, so it stays unwritten.
    quiet: bool,
    /// Where the circuit first has each word or comparison.
    places: HashMap<u16, usize>,
}

impl Diagram<'_> {
    fn text(&self, words: impl FnOnce() -> String) -> String {
        if self.quiet { String::new() } else { words() }
    }

    fn bind(&mut self, name: &str, rhs: &str) -> Result<()> {
        self.bindings += 1;
        ensure!(self.bindings <= self.budget, "the decision diagram exceeded the proof budget");
        spend(1)?;
        if !self.quiet {
            writeln!(&mut self.script, "  let {name} = {rhs} in")?;
        }
        Ok(())
    }

    fn node(&mut self, x: Input, pair: [Id; 2]) -> Id {
        if pair[0] == pair[1] {
            return pair[0];
        }
        *self.shared.entry((x, pair)).or_insert_with(|| {
            self.nodes.push((x, pair));
            let i = self.nodes.len() + 1;
            if !self.quiet {
                let [l, h] = pair.map(term);
                writeln!(&mut self.script, "  let d{i} = sel {} {l} {h} in", self.circuit.name(x)).unwrap();
            }
            i
        })
    }

    fn top(&self, i: Id) -> Option<Input> {
        i.checked_sub(2).map(|j| self.nodes[j].0)
    }

    fn rank(&self, x: &Input) -> (usize, u16, u8, u16) {
        if self.order.cut && !self.order.open {
            // What was built together belongs together, such as the tag of an element and the condition for that variant.
            return (self.places[&x.arg], 0, rats_layout::order(x.bit, true), x.arg);
        }
        let group = if self.order.apart { self.circuit.group(x.arg) } else { 0 };
        (if x.arg >= CUT { 0 } else { 1 + usize::from(!x.tag) }, group, rats_layout::order(x.bit, self.order.high), x.arg)
    }

    fn expand(&self, i: Id, x: Input) -> ([Id; 2], String) {
        if self.top(i) == Some(x) {
            let pair = self.nodes[i - 2].1;
            let show = || {
                let [a, b] = pair.map(term);
                format!("(λ v. sel v {a} {b})")
            };
            (pair, self.text(show))
        } else {
            ([i, i], self.text(|| format!("(λ _. {})", term(i))))
        }
    }

    /// Apply a three-way select to already reduced operands. At every step split
    /// on the first bit read by *any* operand and specialize all three together.
    fn reduce(&mut self, args: [Id; 3]) -> Result<(Id, String)> {
        let [c, l, h] = args;
        if c <= ON {
            let r = if c == OFF { l } else { h };
            return Ok((r, self.text(|| format!("(same {{a = {}}})", term(r)))));
        }
        if l == h {
            return Ok((l, self.text(|| format!("(merge {} {})", term(c), term(l)))));
        }
        if l == OFF && h == ON {
            return Ok((c, self.text(|| format!("(branch {})", term(c)))));
        }
        if let Some((id, i)) = self.steps.get(&args) {
            return Ok((*id, self.text(|| format!("s{i}"))));
        }
        let x = args.into_iter().filter_map(|a| self.top(a)).min_by_key(|x| self.rank(x)).unwrap();
        let expanded = args.map(|i| self.expand(i, x));
        let (a, p) = self.reduce(std::array::from_fn(|i| expanded[i].0[0]))?;
        let (b, q) = self.reduce(std::array::from_fn(|i| expanded[i].0[1]))?;
        let [f, g, h] = expanded.map(|(_, fun)| fun);
        let id = self.node(x, [a, b]);
        let proof = if self.quiet {
            String::new()
        } else if a == b {
            format!("agree {f} {g} {h} {} {p} {q} {}", term(a), self.circuit.name(x))
        } else {
            format!("split {f} {g} {h} {} {} {p} {q} {}", term(a), term(b), self.circuit.name(x))
        };
        let index = self.steps.len();
        let name = self.text(|| format!("s{index}"));
        self.bind(&name, &proof)?;
        self.steps.insert(args, (id, index));
        Ok((id, name))
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn branches_and_independent_arguments() {
        let mut c = Circuit::default();
        let a = c.input(0, 1)[0];
        let b = c.input(1, 1)[0];
        let f = c.or(a, b);
        let g = c.or(b, a);
        let e = c.eq(f, g);
        let cert = c.certify(e, 2).unwrap();
        assert!(cert.answer.unwrap().contains("progress"));
        // A limit stops the proof, and ends with the search that it was for.
        let (found, spent) = limited(2, || c.certify(e, 2));
        assert!(found.is_err() && spent);
        let (found, spent) = limited(1000, || c.certify(e, 2));
        assert!(found.is_ok() && !spent && c.certify(e, 2).is_ok());
        let n = c.eq(a, f);
        assert_eq!(c.certify(n, 2).unwrap().answer.unwrap_err(), vec![0, 1]);
    }
}
#[test]
fn diagrams_match_exhaustive_four_bit_tables() {
    let mut seed = 37u32;
    for _ in 0..200 {
        let mut c = Circuit::default();
        let mut entries = vec![(OFF, 0u16), (ON, u16::MAX)];
        for (index, table) in [0xaaaa, 0xcccc, 0xf0f0, 0xff00].into_iter().enumerate() {
            entries.push((c.input(index as u16, 1)[0], table));
        }
        for _ in 0..28 {
            let mut pick = || {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                entries[(seed >> 8) as usize % entries.len()]
            };
            let (b, bt) = pick();
            let (x, xt) = pick();
            let (y, yt) = pick();
            entries.push((c.sel(b, x, y), (!bt & xt) | (bt & yt)));
        }
        for &(id, table) in entries.iter().rev().take(4) {
            for (high, apart) in [(true, false), (false, false), (true, true), (false, true)] {
                let answer = c.search(id, 4, Order { high, apart, cut: false, open: false }, PROOF).unwrap().answer;
                match answer {
                    Ok(_) => assert_eq!(table, u16::MAX),
                    Err(vs) => {
                        let arg = vs.iter().enumerate().fold(0, |a, (i, b)| a | (b << i));
                        assert!(arg < 16);
                        assert_eq!((table >> arg) & 1, 0);
                    }
                }
            }
        }
    }
}

#[test]
fn a_lemma_rules_out_what_comparisons_cannot_be_together() {
    // Three words, the last of them a choice by a comparison, as with an element from one of two tables.
    let less = |c: &mut Circuit, a: &[Id], b: &[Id]| {
        let less = a.iter().zip(b).fold(OFF, |rest, (&x, &y)| {
            let (l, h) = (c.sel(y, rest, ON), c.sel(y, OFF, rest));
            c.sel(x, l, h)
        });
        c.compared(less);
        less
    };
    for chain in [true, false] {
        let mut c = Circuit::default();
        let [a, b, x, y, t, base] = [0, 1, 2, 3, 4, 5].map(|arg| c.input(arg, 64));
        let first = less(&mut c, &t, &base);
        let name = x.iter().zip(&y).map(|(x, y)| c.sel(first, *x, *y)).collect::<Vec<_>>();
        // name < a, and not b < a, so name < b. Without the second there is a counterexample.
        let (near, over, far) = (less(&mut c, &name, &a), less(&mut c, &b, &a), less(&mut c, &name, &b));
        let given = if chain { c.or(over, far) } else { far };
        let goal = c.sel(near, ON, given);
        let found = c.compare(goal, 6, PROOF);
        assert_eq!(found.is_ok(), chain);
        let found = c.certify(goal, 6).unwrap();
        assert_eq!(found.answer.is_ok_and(|text| text.contains("byTest")), chain);
    }
}
