//! Rattle can't read this crate, because of the `impl` for `str`.
pub trait Loud { fn loud(&self) -> String; fn len(&self) -> usize; }
impl Loud for str { fn loud(&self) -> String { self.to_uppercase() } fn len(&self) -> usize { panic!() } }
pub trait Twin: ToOwned { fn twin(&self) -> Self::Owned; }
impl Twin for str { fn twin(&self) -> Self::Owned { self.to_string() } }
impl Loud for Vec<u8> { fn loud(&self) -> String { String::new() } fn len(&self) -> usize { panic!() } }
pub struct Token(pub u8);
