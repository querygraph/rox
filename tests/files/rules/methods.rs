//! Rules on methods, with `self` by reference, by mutable reference and by value.

pub struct Tank {
    pub level: u32,
    pub limit: u32,
}

impl Tank {
    //@ panics only when level > limit
    //@ ensures result.level == level && result.limit == limit
    pub fn new(level: u32, limit: u32) -> Tank {
        assert!(level <= limit);
        Tank { level, limit }
    }

    //@ panics only when self.limit < self.level
    //@ ensures result + self.level == self.limit
    pub fn room(&self) -> u32 {
        self.limit - self.level
    }

    //@ panics only when self.level + amount > u32::MAX
    //@ ensures new(self).level == old(self).level + amount && new(self).limit == old(self).limit
    pub fn fill(&mut self, amount: u32) {
        self.level += amount;
    }

    //@ ensures result == self.level
    pub fn empty(self) -> u32 {
        self.level
    }
}
