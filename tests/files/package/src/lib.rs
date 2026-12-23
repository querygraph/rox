mod parts;

mod within {
    pub mod deep;
}

pub fn twice(x: u32) -> u32 {
    parts::half(x) + crate::parts::half(x)
}

pub fn far(x: u32) -> u32 {
    within::deep::quarter(x)
}
