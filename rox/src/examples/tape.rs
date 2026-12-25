// Random inputs for one function, and a smaller one for each that makes it panic.
//
// `examples.rs` writes this file into the copy of the crate that it runs. An input is made from a row of numbers, the
// tape. A smaller number makes a simpler value, and past the end every number is 0. So to find a simpler input we only
// shorten the tape and lower its numbers. The text of a call is written while its values are made.
extern crate std;
use self::std::boxed::Box;
use self::std::string::{String, ToString};
use self::std::sync::Mutex;
use self::std::time::{Duration, Instant};
use self::std::vec::Vec;
use self::std::{format, panic, println};

const RUNS: usize = 4000;
const LONGEST: usize = 32; // elements of a list
const LOOKING: Duration = Duration::from_millis(1300);
const TRIES: usize = 5000; // to make one failure simpler
const LETTERS: [char; 16] = ['a', '0', ' ', 'b', '1', '-', 'é', '.', '9', 'Z', '/', '"', '\\', '\n', '😀', '\0'];

pub struct Tape {
    given: Vec<u64>,
    next: usize,
    said: String,
    ready: bool,
    again: bool,
    told: bool,
}

/// Whether a condition holds, or nothing if that can't be told.
pub type Sure = Option<bool>;

pub fn number<T: std::convert::TryInto<i128>>(n: T) -> Option<i128> {
    n.try_into().ok()
}
pub fn not(a: Sure) -> Sure {
    a.map(|a| !a)
}
pub fn and(a: Sure, b: Sure) -> Sure {
    if a == Some(false) || b == Some(false) { Some(false) } else { Some(a? && b?) }
}
pub fn or(a: Sure, b: Sure) -> Sure {
    not(and(not(a), not(b)))
}
pub fn implies(a: Sure, b: Sure) -> Sure {
    or(not(a), b)
}
pub fn same(a: Sure, b: Sure) -> Sure {
    Some(a? == b?)
}
/// Whether it holds for all numbers, or for some. We try only the first ones, so one that differs settles it, and else nothing does.
pub fn each(for_all: bool, holds: &dyn Fn(i128) -> Sure) -> Sure {
    if (0..=LONGEST as i128 + 1).any(|i| holds(i) == Some(!for_all)) { Some(!for_all) } else { None }
}

pub trait Whole {
    /// Whether it takes two numbers of the tape, as a type of 128 bits does. The second is the upper half, so 0 keeps it small.
    const WIDE: bool;
    fn of(n: u128) -> Self;
    fn shown(&self) -> String;
}

macro_rules! whole {
    ($make:expr, $wide:expr, $($t:ident)*) => { $(impl Whole for $t {
        const WIDE: bool = $wide;
        fn of(n: u128) -> $t { $make(n) as $t }
        fn shown(&self) -> String {
            if *self == <$t>::MAX { format!("{}::MAX", stringify!($t)) }
            else if *self == <$t>::MIN && *self != 0 { format!("{}::MIN", stringify!($t)) }
            else { self.to_string() }
        }
    })* };
}
whole!(|n: u128| n, false, u8 u16 u32 u64 usize);
whole!(|n: u128| n, true, u128);
// 0, 1, -1, 2, -2 and so on
whole!(|n: u128| if n % 2 == 1 { ((n / 2) as i128).wrapping_add(1) } else { -((n / 2) as i128) }, false, i8 i16 i32 i64 isize);
whole!(|n: u128| if n % 2 == 1 { ((n / 2) as i128).wrapping_add(1) } else { -((n / 2) as i128) }, true, i128);

impl Tape {
    fn take(&mut self) -> u64 {
        self.next += 1;
        self.given.get(self.next - 1).copied().unwrap_or(0)
    }
    pub fn text(&mut self, text: &str) {
        if !self.again {
            self.said.push_str(text);
        }
    }
    /// Makes the same values once more, for what they were before a call.
    pub fn again(&mut self) {
        self.next = 0;
        self.again = true;
    }
    /// What a rule says of a call that has returned.
    pub fn holds(&mut self, rule: Sure) {
        self.told = rule.is_some();
        if rule == Some(false) {
            self.ready();
            panic!("the rule doesn't hold");
        }
    }
    /// All values are made, so a panic from here on is the function's.
    pub fn ready(&mut self) {
        self.ready = true;
    }
    pub fn whole<T: Whole>(&mut self) -> T {
        let low = u128::from(self.take());
        let high = if T::WIDE { u128::from(self.take()) } else { 0 };
        let made = T::of(high << 64 | low);
        self.text(&made.shown());
        made
    }
    pub fn float(&mut self, name: &str) -> f64 {
        let n = self.take();
        let made = match n {
            0..=999 => n as f64,
            1000..=1999 => -((n - 999) as f64) / 2.0,
            _ => [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 1e30, 1e-30][(n % 5) as usize],
        };
        let said = if made.is_nan() {
            format!("{name}::NAN")
        } else if made.is_infinite() {
            format!("{name}::{}INFINITY", if made < 0.0 { "NEG_" } else { "" })
        } else {
            format!("{made:?}")
        };
        self.text(&said);
        made
    }
    pub fn bool(&mut self) -> bool {
        let made = self.take() % 2 == 1;
        self.text(if made { "true" } else { "false" });
        made
    }
    fn letter(&mut self) -> char {
        let n = self.take();
        match LETTERS.get(n as usize) {
            Some(letter) => *letter,
            None => (b' ' + (n % 95) as u8) as char,
        }
    }
    pub fn char(&mut self) -> char {
        let made = self.letter();
        self.text(&format!("{made:?}"));
        made
    }
    pub fn str(&mut self) -> String {
        let mut made = String::new();
        while made.len() < LONGEST && self.take() != 0 {
            made.push(self.letter());
        }
        self.text(&format!("{made:?}"));
        made
    }
    pub fn list<T>(&mut self, each: &mut dyn FnMut(&mut Tape) -> T) -> Vec<T> {
        let mut made = Vec::new();
        while made.len() < LONGEST && self.take() != 0 {
            if !made.is_empty() {
                self.text(", ");
            }
            made.push(each(self));
        }
        made
    }
    pub fn array<T, const N: usize>(&mut self, each: &mut dyn FnMut(&mut Tape) -> T) -> [T; N] {
        self.text("[");
        let made = std::array::from_fn(|i| {
            if i > 0 {
                self.text(", ");
            }
            each(self)
        });
        self.text("]");
        made
    }
    pub fn option<T>(&mut self, each: &mut dyn FnMut(&mut Tape) -> T) -> Option<T> {
        if self.take() == 0 {
            self.text("None");
            return None;
        }
        self.text("Some(");
        let made = each(self);
        self.text(")");
        Some(made)
    }
}

/// The program ends soon, so nothing here is given back.
pub fn leak<T>(value: T) -> &'static mut T {
    Box::leak(Box::new(value))
}
pub fn leak_list<T>(list: Vec<T>) -> &'static mut [T] {
    Box::leak(list.into_boxed_slice())
}

/// Numbers that are often small or next to a power of two, the same ones each time.
struct Chance(u64);

impl Chance {
    fn any(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut n = self.0;
        n = (n ^ (n >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        n = (n ^ (n >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        n ^ (n >> 31)
    }
    fn number(&mut self) -> u64 {
        let n = self.any();
        match self.any() % 9 {
            0 => 0,
            1..=3 => n % 12,
            4 | 5 => n % 300,
            6 => (1u64 << (n % 64)).wrapping_add((n >> 8) % 3).wrapping_sub(1),
            7 => (1u64 << [8, 16, 32, 63][(n % 4) as usize]).wrapping_sub((n >> 8) % 4),
            _ => n,
        }
    }
}

struct Failure {
    tape: Vec<u64>,
    call: String,
    at: String, // the file, the line and the message
}

fn run(tape: &[u64], at: &Mutex<String>, call: &dyn Fn(&mut Tape), told: &mut usize) -> Option<Failure> {
    let mut made = Tape { given: tape.to_vec(), next: 0, said: String::new(), ready: false, again: false, told: false };
    let failed = panic::catch_unwind(panic::AssertUnwindSafe(|| call(&mut made))).is_err();
    *told += usize::from(made.told);
    if !failed || !made.ready {
        return None;
    }
    made.given.truncate(made.next);
    let at = at.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();
    Some(Failure { tape: made.given, call: made.said, at })
}

fn place(at: &str) -> Vec<&str> {
    at.split('\t').take(2).collect()
}

/// Make a failure simpler, as long as it stays at the same line. `better` hears of each step, in case the next one
/// never comes back.
fn shrink(mut best: Failure, at: &Mutex<String>, call: &dyn Fn(&mut Tape), better: &mut dyn FnMut(&Failure)) -> Failure {
    let mut left = TRIES;
    let mut attempt = |best: &mut Failure, tape: Vec<u64>| -> bool {
        if left == 0 {
            return false;
        }
        left -= 1;
        let Some(found) = run(&tape, at, call, &mut 0).filter(|found| place(&found.at) == place(&best.at)) else { return false };
        *best = found;
        better(best);
        true
    };
    loop {
        let before = best.tape.clone();
        for size in [16, 8, 4, 3, 2, 1] {
            let mut from = 0;
            while from + size <= best.tape.len() {
                let mut tape = best.tape.clone();
                tape.drain(from..from + size);
                if !attempt(&mut best, tape) {
                    from += 1;
                }
            }
        }
        // By an even step, a whole number keeps its sign.
        for (i, even) in (0..best.tape.len()).flat_map(|i| [(i, false), (i, true)]) {
            let mut step = best.tape.get(i).copied().unwrap_or(0);
            while step > 0 {
                let by = if even { step & !1 } else { step };
                let mut tape = best.tape.clone();
                let lower = tape.get(i).and_then(|n| n.checked_sub(by)).filter(|_| by > 0);
                let Some(lower) = lower else {
                    step /= 2;
                    continue;
                };
                tape[i] = lower;
                if !attempt(&mut best, tape) {
                    step /= 2;
                }
            }
        }
        if best.tape == before {
            return best;
        }
    }
}

pub fn search(mark: &str, at: &Mutex<String>, call: &dyn Fn(&mut Tape)) {
    let (start, mut chance, mut told) = (Instant::now(), Chance(1), 0);
    let mut tell = |found: &Failure| println!("\n{mark}\t={}\t{}", found.call, found.at);
    for _ in 0..RUNS {
        if start.elapsed() > LOOKING {
            break;
        }
        let tape: Vec<u64> = (0..160).map(|_| chance.number()).collect();
        if let Some(found) = run(&tape, at, call, &mut told) {
            tell(&found);
            shrink(found, at, call, &mut tell);
            return;
        }
    }
    // No call: these many inputs told something, and none of them fails.
    println!("\n{mark}\t=\t\t{told}\t");
}
