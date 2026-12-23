//! For work on Rox: the files that Rox reads of a crate, as `files PROJECT CRATE [--build-scripts]`.
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let top = rox::krate::find_with(std::path::Path::new(&args[0]), &Default::default(), args.contains(&"--build-scripts".to_string()))
        .unwrap_or_else(|e| panic!("{}", e.0));
    for of in top.closure().iter().filter(|c| c.name.split(' ').next() == Some(&args[1])) {
        println!("{} {:?}", of.name, of.features);
        of.files.iter().for_each(|(name, text)| println!("{name} {}", text.len()));
    }
}
