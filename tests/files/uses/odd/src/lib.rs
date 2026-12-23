//! Rattle can't read this crate, because of the impls of `Twin`.
pub trait Loud { fn loud(&self) -> String; fn len(&self) -> usize; }
impl Loud for str { fn loud(&self) -> String { self.to_uppercase() } fn len(&self) -> usize { panic!() } }
pub trait Twin: ToOwned { fn twin(&self) -> Self::Owned; }
impl Twin for str { fn twin(&self) -> Self::Owned { self.to_string() } }
impl Loud for Vec<u8> { fn loud(&self) -> String { String::new() } fn len(&self) -> usize { panic!() } }
pub struct Token(pub u8);
// Rox can leave out the impls, but not a macro that brings in another crate. So this crate stays one that can't be read.
macro_rules! twin { ($t:ty) => { extern crate alloc as more; impl Twin for $t { fn twin(&self) -> Self::Owned { self.to_owned() } } } }
twin!(std::path::Path);
