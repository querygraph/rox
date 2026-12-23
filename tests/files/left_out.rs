//! Items that Rattle can't read go, with all that could mean something else without them. The rest is checked.
use std::ops::Deref;
use std::path::{Path, PathBuf};

pub struct Wrapped {
    path: PathBuf,
}

// A type without a size, where Rattle wants one.
impl Deref for Wrapped {
    type Target = Path;
    fn deref(&self) -> &Path {
        &self.path
    }
}

pub fn unwrap(w: Wrapped) -> PathBuf {
    w.path
}

pub trait Shout {
    type Owned: ?Sized;
    fn shout(&self) -> usize;
}

impl Shout for str {
    type Owned = str;
    fn shout(&self) -> usize {
        self.len()
    }
}

pub trait Whisper {
    fn whisper(&self) -> usize;
}

impl Whisper for str {
    fn whisper(&self) -> usize {
        self.len() / 2
    }
}

pub fn quiet(text: &str) -> usize {
    text.whisper()
}

pub fn half(a: u32) -> u32 {
    if cfg!(windows) { a - 1 } else { a / 2 }
}

pub fn less(a: u32) -> u32 {
    a - 1
}
