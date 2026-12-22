use std::fmt;
pub fn midpoint(low: usize, high: usize) -> usize {
    low + (high - low) / 2
}
pub fn caller(a: usize, b: usize) -> usize { midpoint(a, b) }
pub struct P { x: u32, y: u32 }
impl P {
    pub fn sum(&self) -> u32 { self.x + self.y }
}
impl fmt::Display for P {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { write!(f, "{}", self.x + self.y) }
}
impl std::ops::Add for P {
    type Output = P;
    fn add(self, o: P) -> P { P { x: self.x + o.x, y: self.y } }
}
pub fn pick<T: Clone>(v: &[T], i: usize) -> T where T: PartialEq { v[i].clone() }
pub fn twice(v: &[u32]) -> Vec<u32> { v.iter().map(|x| x * 2).collect() }
pub fn read(s: &str) -> i32 { s.parse::<i32>().unwrap() }
pub fn boom(n: u8) -> u8 { if n > 3 { panic!("no") } else { n } }
pub fn sl(b: &[u8], n: usize) -> &[u8] { &b[..n] }
pub fn dv(a: i32, b: i32) -> i32 { a / b }
pub fn neg(a: i32) -> i32 { -a }
pub fn sh(a: u32, b: u32) -> u32 { a << b }
pub fn chk(a: u32) { assert!(a < 9); }
pub fn ex(o: Option<u8>) -> u8 { o.expect("x") }
mod inner { pub fn deep(a: u8) -> u8 { a - 1 } }

#[cfg(test)]
mod tests {
    #[test]
    fn left_out() { assert_eq!(super::midpoint(9, 1), 0) }
}
