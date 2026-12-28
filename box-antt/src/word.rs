//! The executable mathematical model. A W64 is (low W32, high W32),
//! with the same order down to individual bits as in Lux. No built-in
//! arithmetic, libraries or native extensions are used by the kernels.
use std::collections::BTreeSet;
use std::fmt::Write;

pub fn ty(n: u8) -> String {
    if n == 1 { "Bit".into() } else { format!("W{n}") }
}

pub fn literal(n: u8, x: u64) -> String {
    if n == 1 {
        return if x == 0 { "off" } else { "on" }.into();
    }
    if x == 0 {
        return format!("zero{n}");
    }
    if x == u64::MAX >> (64 - n) {
        return format!("ones{n}");
    }
    let h = n / 2;
    format!("({}, {})", literal(h, x & ((1u64 << h) - 1)), literal(h, x >> h))
}

/// Follow the low/high pairs to an aligned subtree or a single bit.
pub fn path(mut name: String, mut width: u8, first: u8, size: u8) -> String {
    while width > size {
        width /= 2;
        name.push_str(if first & width == 0 { ".0" } else { ".1" });
    }
    name
}

/// Rats classifies spans within one word. Box renders the AnTT pairs.
fn block(width: u8, count: u8, left: bool, start: u8, size: u8) -> String {
    let span = rats_layout::shift_block(width, count, left, start, size);
    if span.zero {
        return literal(size, 0);
    }
    if span.full && span.first & (size - 1) == 0 {
        return path("x".into(), width, span.first, size);
    }
    let h = size / 2;
    format!("({}, {})", block(width, count, left, start, h), block(width, count, left, start + h, h))
}

fn window(width: u8, offset: i8, size: u8) -> String {
    let count = offset.unsigned_abs();
    if count >= width {
        return literal(size, 0);
    }
    // Zero-extend outside the input word. Only ask shift_block about
    // nonempty spans inside the word, as required by its Rattle contract.
    if size > width {
        let h = size / 2;
        return format!("({}, {})", window(width, offset, h), literal(h, 0));
    }
    block(width, count, offset < 0, 0, size)
}

#[derive(Default)]
pub struct Library {
    windows: BTreeSet<(u8, i8, u8)>,
}

impl Library {
    pub fn projection(&mut self, from: u8, offset: i8, to: u8) -> String {
        self.windows.insert((from, offset, to));
        window_name(from, offset, to)
    }

    pub fn text(&self) -> String {
        let mut s = include_str!("Bit.antt").to_string();
        let mut def = |name: &str, params: &str, sig: &str, rhs: &str| writeln!(s, "\nabbrev pub {name} : {sig}\n{name}{params} = {rhs}").unwrap();
        for n in [2, 4, 8, 16, 32, 64] {
            let h = n / 2;
            let t = ty(n);
            let u = ty(h);
            def(&t, "", "Type 0", &format!("{u} × {u}"));
            for (name, v) in [("zero", 0), ("ones", u64::MAX >> (64 - h))] {
                let fill = literal(h, v);
                def(&format!("{name}{n}"), "", &t, &format!("({fill}, {fill})"));
            }
            for op in ["or", "and", "xor"] {
                def(&format!("{op}{n}"), " x y", &format!("{t} → {t} → {t}"), &format!("({op}{h} x.0 y.0, {op}{h} x.1 y.1)"));
            }
            def(&format!("inv{n}"), " x", &format!("{t} → {t}"), &format!("(inv{h} x.0, inv{h} x.1)"));
            def(&format!("choose{n}"), " c x y", &format!("Bit → {t} → {t} → {t}"), &format!("(choose{h} c x.0 y.0, choose{h} c x.1 y.1)"));
            def(&format!("eq{n}"), " x y", &format!("{t} → {t} → Bit"), &format!("and1 (eq{h} x.0 y.0) (eq{h} x.1 y.1)"));
            def(&format!("cmp{n}"), " x y z", &format!("{t} → {t} → Bit → Bit"), &format!("cmp{h} x.1 y.1 (cmp{h} x.0 y.0 z)"));
            def(
                &format!("adc{n}"),
                " x y c",
                &format!("{t} → {t} → Bit → {t} × Bit"),
                &format!("let l = adc{h} x.0 y.0 c in let r = adc{h} x.1 y.1 l.1 in ((l.0, r.0), r.1)"),
            );
            if n >= 8 {
                for (op, carry, operand) in [("add", "off", "y".to_owned()), ("sub", "on", format!("(inv{n} y)"))] {
                    let r = format!("(adc{n} x {operand} {carry})");
                    let ok = if op == "add" { format!("inv1 {r}.1") } else { format!("{r}.1") };
                    def(&format!("{op}{n}"), " x y", &format!("{t} → {t} → {t}"), &format!("{r}.0"));
                    def(&format!("{op}Ok{n}"), " x y", &format!("{t} → {t} → Bit"), &ok);
                }
            }
        }
        for &(n, k, m) in &self.windows {
            def(&window_name(n, k, m), " x", &format!("W{n} → W{m}"), &window(n, k, m));
        }
        s
    }
}

fn window_name(from: u8, offset: i8, to: u8) -> String {
    if from != to || offset == 0 {
        return format!("cast{from}_{to}");
    }
    format!("{}{from}_{}", if offset < 0 { "shl" } else { "shr" }, offset.unsigned_abs())
}

#[cfg(test)]
mod tests {
    use super::*;

    // Decode the printed projections into input bit numbers. This oracle
    // doesn't use either Rats function or Box's symbolic circuit.
    fn wiring(width: u8, text: &str) -> Vec<Option<u8>> {
        let mut bits = Vec::new();
        for leaf in text.split(['(', ')', ',', ' ']).filter(|s| !s.is_empty()) {
            if leaf == "off" {
                bits.push(None);
            } else if let Some(n) = leaf.strip_prefix("zero") {
                bits.resize(bits.len() + n.parse::<usize>().unwrap(), None);
            } else {
                let mut range = 0..width;
                for step in leaf.strip_prefix('x').unwrap().split('.').skip(1) {
                    let mid = (range.start + range.end) / 2;
                    assert!(mid > range.start);
                    range = match step {
                        "0" => range.start..mid,
                        "1" => mid..range.end,
                        _ => panic!("bad projection {leaf}"),
                    };
                }
                bits.extend(range.map(Some));
            }
        }
        bits
    }

    #[test]
    fn every_shift_and_unsigned_cast_matches_signed_indexing() {
        let widths = [8, 16, 32, 64];
        for from in widths {
            for to in widths {
                let limit = if from == to { i16::from(from) } else { 0 };
                for offset in -limit..=limit {
                    let expected = (0..to).map(|i| i16::from(i) + offset).map(|j| (0..i16::from(from)).contains(&j).then_some(j as u8)).collect::<Vec<_>>();
                    assert_eq!(wiring(from, &window(from, offset as i8, to)), expected, "{from} to {to}, offset {offset}");
                }
            }
        }
    }

    #[test]
    fn layout() {
        assert_eq!(window(64, 32, 64), "(x.1, zero32)");
        assert_eq!(window(64, -32, 64), "(zero32, x.0)");
        assert_eq!(window(32, 0, 64), "(x, zero32)");
        assert_eq!(window(64, 0, 32), "x.0");
        assert_eq!(window(4, 1, 4), "((x.0.1, x.1.0), (x.1.1, off))");
    }
}
