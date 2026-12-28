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

/// For a shift or unsigned conversion, give one aligned output block
/// as a tree of projections from x. No C or host shift semantics here.
fn window(width: u8, start: i16, size: u8) -> String {
    let end = start + i16::from(size);
    if end <= 0 || start >= i16::from(width) {
        return literal(size, 0);
    }
    if start >= 0 && end <= i16::from(width) && start % i16::from(size) == 0 {
        let mut path = "x".to_owned();
        let mut n = width;
        while n > size {
            n /= 2;
            path.push_str(if (start as u8) & n == 0 { ".0" } else { ".1" });
        }
        return path;
    }
    let h = size / 2;
    format!("({}, {})", window(width, start, h), window(width, start + i16::from(h), h))
}

#[derive(Default)]
pub struct Library {
    windows: BTreeSet<(u8, i16, u8)>,
}

impl Library {
    pub fn projection(&mut self, from: u8, offset: i16, to: u8) -> String {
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

fn window_name(from: u8, offset: i16, to: u8) -> String {
    if from != to || offset == 0 {
        return format!("cast{from}_{to}");
    }
    format!("{}{from}_{}", if offset < 0 { "shl" } else { "shr" }, offset.unsigned_abs())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout() {
        assert_eq!(window(64, 32, 64), "(x.1, zero32)");
        assert_eq!(window(64, -32, 64), "(zero32, x.0)");
        assert_eq!(window(32, 0, 64), "(x, zero32)");
        assert_eq!(window(64, 0, 32), "x.0");
        assert_eq!(window(4, 1, 4), "((x.0.1, x.1.0), (x.1.1, off))");
    }
}
