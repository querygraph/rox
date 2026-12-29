//! A certificate generator, outside the trust boundary of the AnTT theorem.
//! Each edge of the ordered decision diagram denotes an AnTT bit expression.
//! Each rewrite gets a path from the old expression to the new one. In particular,
//! *none* of this module's decisions (including variable order, merging equal
//! subgraphs, or deciding that a goal is true) need to be trusted by the kernels.
use anyhow::{Result, ensure};
use std::collections::HashMap;
use std::fmt::Write;

pub type Id = usize;
pub const OFF: Id = 0;
pub const ON: Id = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct Input {
    bit: u8, // Interleave operands. Comparisons usually want the high end first.
    arg: u8,
    width: u8,
    tag: bool, // Which variant an enum has comes before any of its data.
}

impl Input {
    fn name(self) -> String {
        crate::word::path(format!("x{}", self.arg), self.width, self.bit, 1)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Gate {
    Input(Input),
    Select([Id; 3]),
}

#[derive(Default)]
pub struct Circuit {
    gates: Vec<Gate>,
    interned: HashMap<Gate, Id>,
}

impl Circuit {
    fn add(&mut self, gate: Gate) -> Id {
        *self.interned.entry(gate).or_insert_with(|| {
            self.gates.push(gate);
            self.gates.len() + 1
        })
    }

    pub fn input(&mut self, arg: u8, width: u8) -> Vec<Id> {
        self.bits(arg, width, false)
    }

    pub fn tag(&mut self, arg: u8, width: u8) -> Vec<Id> {
        self.bits(arg, width, true)
    }

    fn bits(&mut self, arg: u8, width: u8, tag: bool) -> Vec<Id> {
        (0..width).map(|bit| self.add(Gate::Input(Input { arg, width, bit, tag }))).collect()
    }

    pub fn sel(&mut self, b: Id, l: Id, h: Id) -> Id {
        match b {
            OFF => l,
            ON => h,
            _ => self.add(Gate::Select([b, l, h])),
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

    /// Produce a proof term of `Same goal on`, or exhibit a falsifying input.
    pub fn certify(&self, root: Id, nargs: usize) -> Result<Certificate> {
        let high = self.certify_order(root, nargs, true);
        if high.as_ref().is_ok_and(|h| h.steps <= 250 || h.answer.is_err()) {
            return high;
        }
        let low = self.certify_order(root, nargs, false);
        match (high, low) {
            (Ok(a), Ok(b)) if b.steps < a.steps => Ok(b),
            (Ok(a), _) => Ok(a),
            (_, result) => result,
        }
    }

    fn certify_order(&self, root: Id, nargs: usize, high: bool) -> Result<Certificate> {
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
        let mut out = Diagram { high, ..Diagram::default() };
        let mut ids = vec![OFF; self.gates.len() + 2];
        ids[ON] = ON;
        for (i, gate) in self.gates.iter().enumerate() {
            let n = i + 2;
            if !used[n] {
                continue;
            }
            let (id, proof) = match *gate {
                Gate::Input(input) => (out.node(input, [OFF, ON]), format!("ident {}", input.name())),
                Gate::Select(args) => {
                    let [p, q, s] = args.map(gate_proof);
                    let (result, step) = out.reduce(args.map(|j| ids[j]))?;
                    (result, format!("progress {p} {q} {s} {step}"))
                }
            };
            ids[n] = id;
            out.bind(&format!("p{n}"), &proof)?;
        }
        let result = ids[root];
        let answer = if result == ON {
            out.script.push_str("  ");
            out.script.push_str(&gate_proof(root));
            Ok(out.script)
        } else {
            let mut values = vec![0u64; nargs];
            let mut pos = result;
            while pos != OFF {
                let (input, [l, h]) = out.nodes[pos - 2];
                if l != ON {
                    pos = l;
                } else {
                    values[input.arg as usize] |= 1u64 << input.bit;
                    pos = h;
                }
            }
            Err(values)
        };
        Ok(Certificate { nodes: out.nodes.len(), steps: out.steps.len(), answer })
    }
}

#[derive(Debug)]
pub struct Certificate {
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

#[derive(Default)]
struct Diagram {
    nodes: Vec<(Input, [Id; 2])>,
    shared: HashMap<(Input, [Id; 2]), Id>,
    steps: HashMap<[Id; 3], (Id, usize)>,
    script: String,
    bindings: usize,
    high: bool,
}

impl Diagram {
    fn bind(&mut self, name: &str, rhs: &str) -> Result<()> {
        self.bindings += 1;
        ensure!(self.bindings <= 12_000, "the decision diagram exceeded the proof budget");
        writeln!(&mut self.script, "  let {name} = {rhs} in")?;
        Ok(())
    }

    fn node(&mut self, x: Input, pair: [Id; 2]) -> Id {
        if pair[0] == pair[1] {
            return pair[0];
        }
        *self.shared.entry((x, pair)).or_insert_with(|| {
            self.nodes.push((x, pair));
            let i = self.nodes.len() + 1;
            let [l, h] = pair.map(term);
            writeln!(&mut self.script, "  let d{i} = sel {} {l} {h} in", x.name()).unwrap();
            i
        })
    }

    fn top(&self, i: Id) -> Option<Input> {
        i.checked_sub(2).map(|j| self.nodes[j].0)
    }

    fn expand(&self, i: Id, x: Input) -> ([Id; 2], String) {
        if self.top(i) == Some(x) {
            let pair = self.nodes[i - 2].1;
            let [a, b] = pair.map(term);
            (pair, format!("(λ v. sel v {a} {b})"))
        } else {
            ([i, i], format!("(λ _. {})", term(i)))
        }
    }

    /// Apply a three-way select to already reduced operands. At every step split
    /// on the first bit read by *any* operand and specialize all three together.
    fn reduce(&mut self, args: [Id; 3]) -> Result<(Id, String)> {
        let [c, l, h] = args;
        if c <= ON {
            let r = if c == OFF { l } else { h };
            return Ok((r, format!("(same {{a = {}}})", term(r))));
        }
        if l == h {
            return Ok((l, format!("(merge {} {})", term(c), term(l))));
        }
        if l == OFF && h == ON {
            return Ok((c, format!("(branch {})", term(c))));
        }
        if let Some((id, i)) = self.steps.get(&args) {
            return Ok((*id, format!("s{i}")));
        }
        let x = args.into_iter().filter_map(|a| self.top(a)).min_by_key(|x| (!x.tag, rats_layout::order(x.bit, self.high), x.arg)).unwrap();
        let expanded = args.map(|i| self.expand(i, x));
        let (a, p) = self.reduce(std::array::from_fn(|i| expanded[i].0[0]))?;
        let (b, q) = self.reduce(std::array::from_fn(|i| expanded[i].0[1]))?;
        let [f, g, h] = expanded.map(|(_, fun)| fun);
        let id = self.node(x, [a, b]);
        let proof = if a == b {
            format!("agree {f} {g} {h} {} {p} {q} {}", term(a), x.name())
        } else {
            format!("split {f} {g} {h} {} {} {p} {q} {}", term(a), term(b), x.name())
        };
        let index = self.steps.len();
        let name = format!("s{index}");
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
            entries.push((c.input(index as u8, 1)[0], table));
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
            for high in [true, false] {
                let answer = c.certify_order(id, 4, high).unwrap().answer;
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
