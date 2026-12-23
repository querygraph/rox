//! Rules inside a module, and a caller outside it.

pub mod meter {
    //@ panics only when parts == 0
    pub fn share(total: u64, parts: u64) -> u64 {
        total / parts
    }

    pub mod deeper {
        //@ panics only when value == 0
        pub fn less(value: u8) -> u8 {
            value - 1
        }

        pub fn count(items: &[u8]) -> usize {
            let mut i = 0;
            //@ invariant i <= items.len()
            while i < items.len() {
                i += 1;
            }
            i
        }
    }
}

pub fn half(total: u64) -> u64 {
    meter::share(total, 2)
}

pub fn careless(total: u64, parts: u64) -> u64 {
    meter::share(total, parts)
}
