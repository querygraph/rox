mod parts;

pub fn twice(x: u32) -> u32 {
    parts::half(x) + crate::parts::half(x)
}
