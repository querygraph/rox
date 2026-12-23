//! Functions that a macro writes, and an `unsafe impl` that Rattle can't confirm.
macro_rules! first_of {
    ($name:ident, $t:ty) => {
        pub struct $name(pub Vec<$t>);
        impl $name {
            pub fn first(&self) -> $t { unsafe { *self.0.get_unchecked(0) } }
            pub fn count(&self) -> usize { self.0.len() }
        }
    };
}
first_of!(Bytes, u8);
first_of!(Words, u32);

pub struct Kept<T, F>(T, F);
unsafe impl<T: Sync, F> Sync for Kept<T, F> {}
impl<T, F> Kept<T, F> {
    pub fn get(&self) -> &T { &self.0 }
}

pub fn also_bad(v: &[u8]) -> u8 { unsafe { *v.get_unchecked(1) } }
pub fn after(b: &Bytes) -> u8 { b.first() / 2 }
pub fn may(a: u8) -> u8 { a + 1 }
