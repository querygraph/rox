//! Checked multiplication where no double-width signed word is available.
use super::{Expr, Kind, Reader, Ty};
use anyhow::Result;

const WORD: Ty = Ty::Word(64);
const SIGN: u64 = 1 << 63;

fn lit(value: u64) -> Expr {
    Expr { ty: WORD, kind: Kind::Lit(value) }
}

/// A resolved i64 literal has one field containing its bits.
fn constant(e: &Expr) -> Option<i64> {
    if let Kind::Tuple(fields) = &e.kind
        && let [Expr { kind: Kind::Lit(bits), .. }] = fields.as_slice()
    {
        return Some(*bits as i64);
    }
    None
}

/// Exactly the interval of x for which x * n fits. Division towards zero
/// rounds inwards at either endpoint. Avoid evaluating MIN / -1.
fn interval(n: i64) -> (i64, i64) {
    let (min, max) = (i64::MIN, i64::MAX);
    match n {
        0 | 1 => (min, max),
        -1 => (-max, max),
        2.. => (min / n, max / n),
        _ => (max / n, min / n),
    }
}

fn by_constant(x: Expr, n: i64) -> Result<Expr> {
    let (lo, hi) = interval(n);
    // Flip the sign bit to compare in signed order.
    let key = x.clone().binary("^", lit(SIGN))?;
    let fits = key.clone().binary(">=", lit(lo as u64 ^ SIGN))?.binary("&&", key.binary("<=", lit(hi as u64 ^ SIGN))?)?;
    let product = x.binary("wrapping_mul", lit(n.unsigned_abs()))?;
    let bits = if n < 0 { lit(0).binary("wrapping_sub", product)? } else { product };
    Ok(Expr::assert(fits, bits))
}

fn fits_i32(bits: Expr) -> Result<Expr> {
    let key = bits.binary("^", lit(SIGN))?;
    key.clone().binary(">=", lit(SIGN - (1 << 31)))?.binary("&&", key.binary("<", lit(SIGN + (1 << 31)))?)
}

impl Reader<'_, '_> {
    /// The caller binds both operands first, even for multiplication by zero.
    pub(super) fn signed_product(&mut self, a: &Expr, b: &Expr, x: Expr, y: Expr) -> Result<Expr> {
        if let Some(n) = constant(a) {
            return by_constant(y, n);
        }
        if let Some(n) = constant(b) {
            return by_constant(x, n);
        }
        // Two signed 32-bit values have product magnitude at most 2^62.
        // This branch lets a proof use bounds on the operands alone.
        let small = fits_i32(x.clone())?.binary("&&", fits_i32(y.clone())?)?;
        let quick = x.clone().binary("wrapping_mul", y.clone())?;
        // Unsigned magnitudes include |MIN|. Any unsigned overflow is also
        // signed overflow. Among the remaining products only a negative
        // result can have magnitude 2^63.
        let magnitude = |x: Expr| Expr::choose(x.clone().binary(">=", lit(SIGN))?, lit(0).binary("wrapping_sub", x.clone())?, x);
        let negative = x.clone().binary("^", y.clone())?.binary(">=", lit(SIGN))?;
        let product = magnitude(x)?.binary("*", magnitude(y)?)?;
        let slot = self.slot();
        let r = || Expr::var(slot, WORD);
        let limit = Expr::choose(negative.clone(), lit(SIGN), lit(SIGN - 1))?;
        let bits = Expr::choose(negative, lit(0).binary("wrapping_sub", r())?, r())?;
        let checked = Expr::bind(slot, product, Expr::assert(r().binary("<=", limit)?, bits));
        Expr::choose(small, quick, checked)
    }
}

#[test]
fn exact_interval_including_both_endpoints() {
    for n in [i64::MIN, i64::MIN + 1, -4294967296, -7, -3, -2, -1, 0, 1, 2, 3, 7, 4294967296, i64::MAX] {
        let (lo, hi) = interval(n);
        for x in [i64::MIN, lo.saturating_sub(1), lo, -1, 0, 1, hi, hi.saturating_add(1), i64::MAX] {
            let exact = i128::from(x) * i128::from(n);
            assert_eq!((lo..=hi).contains(&x), i64::try_from(exact).is_ok(), "{x} * {n}");
        }
    }
}
