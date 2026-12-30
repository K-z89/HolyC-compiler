//! End-to-end tests for the 10.8.0 feature set: try/catch/throw, Spawn,
//! paren-less calls, macro `#`/`##`, and the REPL.

use std::io::Write;
use std::process::{Command, Stdio};

fn compile_and_run(source: &str) -> (String, String, bool) {
    let c = holyc_compiler::compile_to_c(source).expect("compile to C");
    static SEQ: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let seq = SEQ.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("holycc-features-{}-{seq}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let c_path = dir.join("prog.c");
    let exe = dir.join("prog");
    std::fs::write(&c_path, c).unwrap();
    let build = Command::new("cc")
        .args(["-std=gnu11", "-w"])
        .arg(&c_path)
        .args(["-lm", "-pthread", "-o"])
        .arg(&exe)
        .output()
        .unwrap();
    assert!(
        build.status.success(),
        "cc failed: {}",
        String::from_utf8_lossy(&build.stderr)
    );
    let run = Command::new(&exe).output().unwrap();
    (
        String::from_utf8_lossy(&run.stdout).into_owned(),
        String::from_utf8_lossy(&run.stderr).into_owned(),
        run.status.success(),
    )
}

#[test]
fn try_catch_throw_and_rethrow() {
    let (out, _, ok) = compile_and_run(
        r#"
        U0 Boom(I64 n) { if (n) throw('Boom'); throw(42); }
        I32 main() {
            try { Boom(0); } catch { "inner %lld\n", except_argv; }
            try {
                try { Boom(1); } catch { throw; }
            } catch { "outer %lld\n", except_argv == 'Boom'; }
            return 0;
        }
        "#,
    );
    assert!(ok);
    assert_eq!(out, "inner 42\nouter 1\n");
}

#[test]
fn uncaught_throw_exits_nonzero_with_message() {
    let (_, err, ok) = compile_and_run(r#"I32 main() { throw('Oops'); return 0; }"#);
    assert!(!ok);
    assert!(err.contains("Unhandled exception: 'Oops'"), "stderr: {err}");
}

#[test]
fn except_argv_outside_catch_is_an_error() {
    let err =
        holyc_compiler::compile_to_c("I32 main() { I64 x = except_argv; return 0; }").unwrap_err();
    assert!(err.to_string().contains("except_argv"), "{err}");
}

#[test]
fn spawn_and_wait() {
    let (out, _, ok) = compile_and_run(
        r#"
        I64 slot;
        U0 Worker(I64 v) { slot = v * 2; }
        I32 main() {
            I64 h = Spawn(Worker, 21);
            Wait(h);
            "%lld\n", slot;
            I64 h2 = Spawn(&Worker, 5);
            Wait(h2);
            "%lld\n", slot;
            return 0;
        }
        "#,
    );
    assert!(ok);
    assert_eq!(out, "42\n10\n");
}

#[test]
fn spawn_rejects_bad_targets() {
    for src in [
        // Unknown function.
        "I32 main() { I64 h = Spawn(Nope, 1); return 0; }",
        // Too many parameters.
        "U0 W(I64 a, I64 b) {} I32 main() { I64 h = Spawn(W, 1); return 0; }",
        // Missing required argument.
        "U0 W(I64 a) {} I32 main() { I64 h = Spawn(W); return 0; }",
    ] {
        assert!(holyc_compiler::compile_to_c(src).is_err(), "src: {src}");
    }
}

#[test]
fn paren_less_call_and_its_errors() {
    let (out, _, ok) = compile_and_run(
        r#"
        U0 Hi() { "hi\n"; }
        U0 Banner(U8 *t = "banner") { "%s\n", t; }
        I32 main() { Hi; Banner; return 0; }
        "#,
    );
    assert!(ok);
    assert_eq!(out, "hi\nbanner\n");

    // Needs arguments: helpful error.
    let err = holyc_compiler::compile_to_c("U0 Need(I64 x) {} I32 main() { Need; return 0; }")
        .unwrap_err();
    assert!(err.to_string().contains("paren-less"), "{err}");

    // A variable statement is not a call.
    let (out, _, ok) = compile_and_run("I32 main() { I64 Hi = 3; Hi; \"%lld\\n\", Hi; return 0; }");
    assert!(ok);
    assert_eq!(out, "3\n");
}

#[test]
fn macro_stringify_and_paste() {
    let (out, _, ok) = compile_and_run(
        r#"
        #define STR(x) #x
        #define CAT(a, b) a##b
        #define MAKE(name) I64 Get##name() { return 7; }
        MAKE(Answer)
        I32 main() {
            I64 my_var = 5;
            "%s %lld %lld\n", STR(hello   world), CAT(my_, var), GetAnswer();
            return 0;
        }
        "#,
    );
    assert!(ok);
    assert_eq!(out, "hello world 5 7\n");

    // '#' before a non-parameter is an error.
    assert!(holyc_compiler::compile_to_c(
        "#define BAD(x) #y\nI32 main() { U8 *s = BAD(1); return 0; }"
    )
    .is_err());
}

#[test]
fn repl_session_with_rollback() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_holycc"))
        .arg("repl")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(
            b"I64 Add(I64 a, I64 b)\n{\n  return a + b;\n}\nAdd(20, 22);\nbroken line;\nAdd(1, 2);\n:quit\n",
        )
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("42\n"), "repl output: {text}");
    assert!(text.contains("error:"), "repl output: {text}");
    assert!(text.contains("\n3\n"), "repl output: {text}");
}
