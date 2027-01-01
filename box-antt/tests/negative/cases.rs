// Function, overall answer, answers in statement order, VM observation.
// The two controls must succeed. Declining every function cannot pass.
pub const CASES: &[(&str, &str, &[&str], &str)] = &[
    ("earlier", "refuted", &["refuted"], "integer_overflow"),
    ("discarded", "refuted", &["refuted", "refuted"], "shift_out_of_bounds"),
    ("impossible", "unknown", &[], "requires_violation"),
    ("too_soon", "open", &["open"], "bounds_check"),
    ("after_guard", "proved", &["proved"], ""),
    ("quote", "proved", &["proved"], ""),
    ("second", "refuted", &["proved", "refuted"], "ensures_violation"),
    ("crossing", "open", &["open"], "integer_overflow"),
    ("reply", "open", &["open"], "integer_overflow"),
    ("doubled", "refuted", &["refuted"], "integer_overflow"),
    ("index", "refuted", &["refuted"], "bounds_check"),
];
