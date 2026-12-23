fn main() {
    let a: Vec<String> = std::env::args().collect();
    let t = rox::source::text(&std::fs::read_to_string(&a[1]).unwrap());
    print!("{}", rox::source::string(&rox::conditions::settled(&t, &a[2..], &Default::default())));
}
