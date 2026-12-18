//! Dependency-free micro-benchmark: `cargo bench` (harness = false).
use std::time::Instant;

fn main() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples");
    let mut big = String::new();
    for (i, name) in ["hello", "defaults", "aggregates", "switch"]
        .iter()
        .enumerate()
    {
        let src = std::fs::read_to_string(dir.join(format!("{name}.HC"))).unwrap();
        // rename entry points so the concatenation has no duplicate definitions
        big.push_str(&src.replace("Main", &format!("Main{i}")));
    }
    println!("input: {} bytes", big.len());
    let bench = |label: &str, f: &dyn Fn()| {
        let runs = 200;
        let t = Instant::now();
        for _ in 0..runs {
            f();
        }
        println!(
            "{label:<12} {:>9.1} µs/iter",
            t.elapsed().as_secs_f64() * 1e6 / runs as f64
        );
    };
    bench("preprocess", &|| {
        let _ = holyc_compiler::preprocess::preprocess(&big);
    });
    bench("lex", &|| {
        let _ = holyc_compiler::lexer::Lexer::new(&big).tokenize();
    });
    bench("full", &|| {
        let _ = holyc_compiler::compile_to_c(&big);
    });
}
