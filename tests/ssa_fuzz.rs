//! Whole-pipeline differential fuzzing: random straight-line HolyC programs are
//! compiled with and without `--ssa-opt`, built with the system C compiler
//! (with -fwrapv so signed overflow wraps like the optimizer assumes), run, and
//! their output compared. Deterministic: fixed seeds, no external crates.
use std::path::Path;
use std::process::Command;

struct Lcg(u64);
impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.0 >> 33
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

fn expr(rng: &mut Lcg, vars: &[String], depth: u32) -> String {
    if depth == 0 || rng.below(4) == 0 {
        return if rng.below(3) == 0 {
            format!("{}", rng.below(13) as i64 - 3)
        } else {
            vars[rng.below(vars.len() as u64) as usize].clone()
        };
    }
    let a = expr(rng, vars, depth - 1);
    match rng.below(10) {
        0 => format!("(-({}))", a),
        1 => format!("(~{})", a),
        2 => format!("({} << {})", a, rng.below(8)),
        3 => format!("({} >> {})", a, rng.below(8)),
        4 => format!("({} / {})", a, rng.below(9) + 1),
        k => {
            let op = ["+", "-", "*", "&", "|", "^"][(k - 5) as usize];
            format!("({} {} {})", a, op, expr(rng, vars, depth - 1))
        }
    }
}

fn program(seed: u64) -> String {
    let mut rng = Lcg(seed + 7);
    let mut vars: Vec<String> = vec!["a".into(), "b".into(), "c".into()];
    let mut body = String::new();
    let mut next = 0;
    for _ in 0..(4 + rng.below(8)) {
        match rng.below(4) {
            0 | 1 => {
                let name = format!("t{next}");
                next += 1;
                body.push_str(&format!(
                    "    I64 {} = {};\n",
                    name,
                    expr(&mut rng, &vars, 3)
                ));
                vars.push(name);
            }
            2 => {
                let t = vars[rng.below(vars.len() as u64) as usize].clone();
                body.push_str(&format!("    {} = {};\n", t, expr(&mut rng, &vars, 3)));
            }
            _ => {
                let t = vars[rng.below(vars.len() as u64) as usize].clone();
                let op = ["+=", "-=", "*=", "^="][rng.below(4) as usize];
                body.push_str(&format!("    {} {} {};\n", t, op, expr(&mut rng, &vars, 2)));
            }
        }
    }
    let ret = vars
        .iter()
        .skip(3)
        .cloned()
        .chain(["a".into(), "b".into(), "c".into()])
        .collect::<Vec<_>>()
        .join(" ^ ");
    format!(
        "I64 F(I64 a, I64 b, I64 c)\n{{\n{body}    return {ret};\n}}\n\nI32 main()\n{{\n    \"%d\\n\", F(3, -4, 5);\n    \"%d\\n\", F(-7, 11, 2);\n    \"%d\\n\", F(0, 1, -1);\n    return 0;\n}}\n"
    )
}

fn build_and_run(c: &str, dir: &Path, tag: &str) -> String {
    let cc = std::env::var("CC").unwrap_or_else(|_| "cc".into());
    let c_path = dir.join(format!("{tag}.c"));
    let exe = dir.join(tag);
    std::fs::write(&c_path, c).unwrap();
    let build = Command::new(&cc)
        .args(["-std=gnu11", "-w", "-O0", "-fwrapv"])
        .arg(&c_path)
        .arg("-lm")
        .arg("-o")
        .arg(&exe)
        .output()
        .expect("could not run the C compiler");
    assert!(
        build.status.success(),
        "{tag}: cc failed:\n{}\n{c}",
        String::from_utf8_lossy(&build.stderr)
    );
    String::from_utf8_lossy(&Command::new(&exe).output().unwrap().stdout).into_owned()
}

#[test]
fn ssa_opt_never_changes_program_output() {
    let dir = std::env::temp_dir().join(format!("holycc-fuzz-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut rewritten = 0;
    for seed in 0..60u64 {
        let src = program(seed);
        let hc = dir.join(format!("p{seed}.HC"));
        std::fs::write(&hc, &src).unwrap();
        let off = holyc_compiler::compile_file_to_c_with_options(
            &hc,
            &[],
            &holyc_compiler::codegen::GenOptions {
                ssa_opt: false,
                ..Default::default()
            },
        )
        .unwrap_or_else(|e| panic!("seed {seed}: compile failed: {e}\n{src}"));
        let on_opts = holyc_compiler::codegen::GenOptions {
            ssa_opt: true,
            ..Default::default()
        };
        let on = holyc_compiler::compile_file_to_c_with_options(&hc, &[], &on_opts).unwrap();
        if on != off {
            rewritten += 1;
        }
        let a = build_and_run(&off, &dir, &format!("off{seed}"));
        let b = build_and_run(&on, &dir, &format!("on{seed}"));
        assert_eq!(a, b, "seed {seed}: output differs with --ssa-opt\n{src}");
    }
    let _ = std::fs::remove_dir_all(&dir);
    assert!(rewritten > 0, "the fuzzer never triggered a rewrite");
}
