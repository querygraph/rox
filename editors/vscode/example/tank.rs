//! Click **Verify** above a function, or choose "Rox: Verify Every Function in This File". This copy is yours to change.

pub struct Tank {
    pub level: u32,
    pub limit: u32,
}

/// Rox reads the rule in the comment and holds the code to it. Read it, and then choose "Approve this rule".
/// Then change `<` to `<=`, and verify again.
//@ panics only when tank.limit < tank.level
pub fn room(tank: &Tank) -> u32 {
    tank.limit - tank.level
}

/// This one never panics, and Rox needs no rule to say so.
pub fn fill(tank: &mut Tank, amount: u32) {
    tank.level = tank.level.saturating_add(amount).min(tank.limit);
}

/// A large tank panics here. Rox shows where, and when.
pub fn percent(tank: &Tank) -> u32 {
    if tank.limit == 0 {
        return 0;
    }
    tank.level * 100 / tank.limit
}
