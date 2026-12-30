//! End-to-end: every `examples/NAME.HC` with a sibling `NAME.expected` is compiled
//! to C, built with the system C compiler, run, and its stdout compared.
//! The same examples are compiled again with the opt-in SSA optimizer
//! (`--ssa-opt`); the output must not change.
use std::path::Path;
use std::process::Command;

fn check_examples(ssa_opt: bool) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let work = std::env::temp_dir().join(format!("holycc-e2e-{}-{}", std::process::id(), ssa_opt));
    std::fs::create_dir_all(&work).unwrap();
    let cc = std::env::var("CC").unwrap_or_else(|_| "cc".into());
    let options = holyc_compiler::codegen::GenOptions {
        ssa_opt,
        ..Default::default()
    };
    let mut checked = 0;
    let mut entries: Vec<_> = std::fs::read_dir(root.join("examples"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    entries.sort();
    for src in entries {
        let expected = src.with_extension("expected");
        if src.extension().and_then(|e| e.to_str()) != Some("HC") || !expected.exists() {
            continue;
        }
        let name = src.file_stem().unwrap().to_string_lossy().into_owned();
        let c = holyc_compiler::compile_file_to_c_with_options(
            &src,
            &[root.join("examples/lib")],
            &options,
        )
        .unwrap_or_else(|e| panic!("{name}: compile failed (ssa_opt={ssa_opt}): {e}"));
        let c_path = work.join(format!("{name}.c"));
        let exe = work.join(&name);
        std::fs::write(&c_path, c).unwrap();
        let build = Command::new(&cc)
            .args(["-std=gnu11", "-w"])
            .arg(&c_path)
            .arg("-lm")
            .arg("-pthread")
            .arg("-o")
            .arg(&exe)
            .output()
            .expect("could not run the C compiler");
        assert!(
            build.status.success(),
            "{name}: cc failed (ssa_opt={ssa_opt}):\n{}",
            String::from_utf8_lossy(&build.stderr)
        );
        let run = Command::new(&exe).output().unwrap();
        assert_eq!(
            String::from_utf8_lossy(&run.stdout),
            std::fs::read_to_string(&expected).unwrap(),
            "{name}: output differs (ssa_opt={ssa_opt})"
        );
        checked += 1;
    }
    let _ = std::fs::remove_dir_all(&work);
    assert!(checked > 0, "no examples/*.expected files found");
}

#[test]
fn examples_produce_expected_output() {
    check_examples(false);
}

#[test]
fn examples_produce_expected_output_with_ssa_opt() {
    check_examples(true);
}

#[test]
fn ssa_example_is_actually_optimized() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let program =
        holyc_compiler::imports::load_program(&root.join("examples/ssa.HC"), &[]).unwrap();
    let on = holyc_compiler::codegen::GenOptions {
        ssa_opt: true,
        ..Default::default()
    };
    let (_, report) = holyc_compiler::codegen::generate_with_options(&program, &on);
    assert!(
        report.runs_rewritten >= 2,
        "expected Mix and Swap to be rewritten: {report:?}"
    );
    assert!(
        report.stats.common_subexpressions >= 2,
        "expected CSE in both functions: {report:?}"
    );
}
