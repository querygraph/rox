//! A full unsigned product can be much larger than a word. Keep its factors
//! until the operation that consumes it, without a wrapping multiplication.
use super::{Around, BOOL, Expr, Field, Kind, Reader, Step, Struct, Ty, option};
use anyhow::{Result, bail, ensure};
use std::{collections::BTreeMap, rc::Rc};

const WORD: Ty = Ty::Word(64);
const DIVIDE: &str = "std.u64.div_rem_wide";

/// Neither a source type nor a pair of writable high and low words.
fn factored() -> Ty {
    let fields = ["left factor", "right factor"].map(|name| Field { name: name.into(), ty: WORD, default: None });
    Ty::Struct(Rc::new(Struct { name: "<u64 product>".into(), fields: fields.into(), eq: false, hash: false }))
}

pub(super) fn product(x: Expr, y: Expr) -> Expr {
    Expr { ty: factored(), kind: Kind::Tuple(vec![x, y]) }
}

impl Reader<'_, '_> {
    pub(super) fn divide_product(&mut self) -> Result<Expr> {
        self.need("(")?;
        let mut args = self.arguments(&[factored(), WORD])?;
        let (Some(d), Some(p)) = (args.pop(), args.pop()) else { bail!("expected a product and a divisor") };
        // Only ?? forgets which of DivByZero and Overflow was raised.
        ensure!(self.peek() == "?" && self.ahead(1) == "?", "unsupported {DIVIDE} without ??");
        if self.check.is_none() {
            bail!(Around(self.shared.open.last().cloned().unwrap_or_default()));
        }
        let note = format!(
            "{DIVIDE} of a full product: zero divisor fails. Otherwise a zero factor gives zero and a factor equal to the divisor cancels. \
             If a factor is at most the divisor, the quotient fits and is at most the other factor. Otherwise overflow is possible. \
             The remainder is below the divisor. Box takes these bounds from the library and allows any result within them"
        );
        self.shared.loops.insert((DIVIDE.into(), usize::MAX), (note, BTreeMap::new()));
        let q = Expr::var(self.fresh("wide quotient".into(), &WORD), WORD);
        let r = Expr::var(self.fresh("wide remainder".into(), &WORD), WORD);
        let ok = Expr::var(self.fresh("wide division succeeded".into(), &BOOL), BOOL);
        // As for a called function's postcondition, only the choices allowed
        // by the library reach the rest of the proof. The arguments ran first.
        let invalid = excluded(p.clone().part(0)?, p.part(1)?, d, q.clone(), r.clone(), ok.clone())?;
        self.steps.push(Step::Leave(invalid, Expr::truth(true)));
        let pair = Expr::tuple(vec![q, r]);
        let Ty::Enum(maybe) = option(pair.ty.clone()) else { unreachable!() };
        Expr::choose(ok, maybe.build("Some", vec![(None, pair)])?, maybe.build("None", vec![])?)
    }
}

/// For d > 0 and y <= d, x*y <= x*d <= MAX*d. Thus floor(x*y/d)
/// fits in a word and is bounded by x. Both factors give such a bound.
fn excluded(x: Expr, y: Expr, d: Expr, q: Expr, r: Expr, ok: Expr) -> Result<Expr> {
    let zero = || Expr { ty: WORD, kind: Kind::Lit(0) };
    let small = |a: &Expr| a.clone().binary("<=", d.clone());
    let exceeds = |a: &Expr, b: &Expr| small(a)?.binary("&&", q.clone().binary(">", b.clone())?);
    let outside = exceeds(&x, &y)?.binary("||", exceeds(&y, &x)?)?;
    let empty = x.clone().binary("==", zero())?.binary("||", y.clone().binary("==", zero())?)?;
    let by_x = x.clone().binary("==", d.clone())?;
    let by_y = y.clone().binary("==", d.clone())?;
    let must_fit = d.clone().binary("!=", zero())?.binary("&&", small(&x)?.binary("||", small(&y)?)?)?;
    let wrong = |expected| q.clone().binary("!=", expected)?.binary("||", r.clone().binary("!=", zero())?);
    // r >= d also excludes every successful answer for a zero divisor.
    let invalid = r
        .clone()
        .binary(">=", d)?
        .binary("||", outside)?
        .binary("||", empty.binary("&&", wrong(zero())?)?)?
        .binary("||", by_x.binary("&&", wrong(y)?)?)?
        .binary("||", by_y.binary("&&", wrong(x)?)?)?;
    Expr::choose(ok, invalid, must_fit)
}

/// Every actual answer must be among the choices, including failure when the
/// product's high word is the divisor. Compare with independent u128 arithmetic.
#[test]
fn includes_full_products() {
    use crate::expr::run;
    let [x, y, d, q, r] = [0, 1, 2, 3, 4].map(|i| Expr::var(i, WORD));
    let invalid = excluded(x, y, d, q, r, Expr::var(5, BOOL)).unwrap();
    let edges = [0, 1, 2, 3, u32::MAX as u64, 1 << 32, (1 << 63) - 1, 1 << 63, u64::MAX - 1, u64::MAX];
    for x in edges {
        for y in edges {
            let p = u128::from(x) * u128::from(y);
            let high = (p >> 64) as u64;
            for d in edges.into_iter().chain([high, high + 1]) {
                let answer = p.checked_div(u128::from(d)).and_then(|v| u64::try_from(v).ok());
                let rem = p.checked_rem(u128::from(d)).unwrap_or_default() as u64;
                let mut inputs = vec![(0, x), (1, y), (2, d), (3, answer.unwrap_or_default()), (4, rem), (5, u64::from(answer.is_some()))];
                assert_eq!(run(&invalid, &mut inputs), Some(0), "{x} * {y} / {d}");
            }
        }
    }
}
