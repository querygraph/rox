pub fn first(bytes: &[u8]) -> u8 {
    unsafe { *bytes.get_unchecked(0) }
}

pub fn fine(x: u8) -> u8 { x }
