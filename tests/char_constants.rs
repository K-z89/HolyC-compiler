use std::process::Command;

const SOURCE: &str = r#"
I64 global_abc = 'ABC';
I64 Identity(I64 value) { return value; }

I32 main() {
    I64 a = 'A';
    I64 b = 'ABC';
    I64 c = 'ABCD';
    I64 d = 'HELLO';
    I64 e = '\n';
    I64 f = '\\';
    I64 g = '\'';
    I64 eight = 'ABCDEFGH';
    I64 latin1 = 'éA';

    if (a != 0x41) return 1;
    if (b != 0x434241 || global_abc != b) return 2;
    if (c != 0x44434241) return 3;
    if (d != 0x4f4c4c4548 || Identity(d) != d) return 4;
    if (e != 10 || f != 92 || g != 39) return 5;
    if (eight != 0x4847464544434241) return 6;
    if (latin1 != 0x41e9) return 7;
    if ((b + 1) != 0x434242 || !(b == 'ABC')) return 8;
    if (('ABC' + 1) != 0x434242) return 10;

    switch (b) {
        case 'ABC': break;
        default: return 9;
    }
    return 0;
}
"#;

fn compile(source: &str, ssa_opt: bool) -> String {
    let preprocessed = holyc_compiler::preprocess::preprocess(source).unwrap();
    let tokens = holyc_compiler::lexer::Lexer::new(&preprocessed)
        .tokenize()
        .unwrap();
    let program = holyc_compiler::parser::Parser::new(tokens)
        .parse_program()
        .unwrap();
    holyc_compiler::semantic::validate(&program).unwrap();
    holyc_compiler::typecheck::validate(&program).unwrap();
    holyc_compiler::codegen::generate_with_options(
        &program,
        &holyc_compiler::codegen::GenOptions {
            ssa_opt,
            ..Default::default()
        },
    )
    .0
}

fn compile_and_run(ssa_opt: bool) {
    let directory = std::env::temp_dir().join(format!(
        "holycc-char-constants-{}-{ssa_opt}",
        std::process::id()
    ));
    std::fs::create_dir_all(&directory).unwrap();
    let c_path = directory.join("char_constants.c");
    let executable = directory.join("char_constants");
    std::fs::write(&c_path, compile(SOURCE, ssa_opt)).unwrap();

    let build = Command::new(std::env::var("CC").unwrap_or_else(|_| "cc".into()))
        .args(["-std=gnu11", "-w"])
        .arg(&c_path)
        .arg("-lm")
        .arg("-o")
        .arg(&executable)
        .output()
        .expect("could not run the system C compiler");
    assert!(
        build.status.success(),
        "C compilation failed:\n{}",
        String::from_utf8_lossy(&build.stderr)
    );

    let output = Command::new(&executable).output().unwrap();
    assert!(
        output.status.success(),
        "program failed with ssa_opt={ssa_opt}: status {}",
        output.status
    );
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn constants_keep_their_values_through_compilation_and_runtime() {
    compile_and_run(false);
    compile_and_run(true);
}

#[test]
fn malformed_constants_report_errors_at_the_literal_line() {
    for (literal, expected) in [
        ("''", "empty character literal"),
        ("'AB", "unterminated character literal"),
        (r"'\q'", "unknown character escape"),
        (r"'\xG'", "expected hexadecimal digits"),
        ("'ABCDEFGHI'", "8-character limit"),
    ] {
        let source = format!("I64 value;\nI64 invalid = {literal};");
        let error = holyc_compiler::compile_to_c(&source)
            .unwrap_err()
            .to_string();
        assert!(error.contains(expected), "{literal}: {error}");
        assert!(error.contains("line 2"), "{literal}: {error}");
    }
}
