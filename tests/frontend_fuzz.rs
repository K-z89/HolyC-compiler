//! Mutation fuzzing of the whole frontend: malformed input must produce an
//! `Err`, never a panic. Deterministic (fixed seed) so failures reproduce.
use std::panic::{catch_unwind, AssertUnwindSafe};

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}

const SNIPPETS: &[&str] = &[
    "{",
    "}",
    "(",
    ")",
    "[",
    "]",
    ";",
    "\"",
    "'",
    "/*",
    "//",
    "#define",
    "#if",
    "#endif",
    "#include",
    "I64 ",
    "U8 ",
    "class ",
    "union ",
    "switch",
    "case ",
    "default:",
    "for(",
    "while(",
    "return ",
    "0x",
    "9999999999999999999999",
    "1e999",
    "\\",
    "\0",
    "ü",
    "`",
    "?",
    "::",
    "->",
    "<<=",
    "&&",
];

fn mutate(rng: &mut Rng, src: &str) -> String {
    let mut bytes = src.as_bytes().to_vec();
    for _ in 0..1 + rng.below(6) {
        if bytes.is_empty() {
            break;
        }
        let at = rng.below(bytes.len());
        match rng.below(4) {
            0 => {
                bytes.remove(at);
            }
            1 => {
                let n = rng.below(40).min(bytes.len() - at);
                bytes.drain(at..at + n);
            }
            2 => {
                let snip = SNIPPETS[rng.below(SNIPPETS.len())].as_bytes();
                bytes.splice(at..at, snip.iter().copied());
            }
            _ => bytes[at] = rng.next() as u8,
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

#[test]
fn mutated_programs_never_panic() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples");
    let mut seeds = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "HC") {
            seeds.push((path.clone(), std::fs::read_to_string(path).unwrap()));
        }
    }
    assert!(!seeds.is_empty());
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let mut failures = Vec::new();
    for (path, src) in &seeds {
        for _ in 0..400 {
            let input = mutate(&mut rng, src);
            let r = catch_unwind(AssertUnwindSafe(|| holyc_compiler::compile_to_c(&input)));
            if r.is_err() {
                failures.push((path.file_name().unwrap().to_owned(), input));
            }
        }
    }
    if let Some((name, input)) = failures.first() {
        panic!(
            "{} inputs panicked; first from {:?}:\n{}",
            failures.len(),
            name,
            input
        );
    }
}

#[test]
fn degenerate_inputs_do_not_panic() {
    for input in [
        "",
        "\0",
        "\"",
        "'",
        "/*",
        "#if",
        "#define",
        "I64",
        "class",
        "}}}}",
        "((((",
        "\u{feff}",
        "9".repeat(400).as_str(),
    ] {
        let r = catch_unwind(|| holyc_compiler::compile_to_c(input));
        assert!(r.is_ok(), "panic on {input:?}");
    }
}
