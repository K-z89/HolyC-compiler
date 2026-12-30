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

#[test]
fn class_inheritance_flattens_parent_fields() {
    let (out, _, ok) = compile_and_run(
        r#"
        class Animal { I64 legs; I64 weight; };
        class Dog : Animal { I64 points; };
        class Puppy : Dog { I64 naps; };
        I64 Score(Animal *a) { return a->legs * 10 + a->weight; }
        I32 main() {
            Puppy p;
            p.legs = 4; p.weight = 6; p.points = 100; p.naps = 5;
            "%lld %lld %lld %lld %lld\n", p.legs, p.weight, p.points, p.naps, Score(&p);
            return 0;
        }
        "#,
    );
    assert!(ok);
    assert_eq!(out, "4 6 100 5 46\n");
}

#[test]
fn inheritance_errors_are_rejected() {
    for (src, needle) in [
        (
            "class A : Missing { I64 x; }; I32 main() { return 0; }",
            "not a declared class",
        ),
        (
            "class A : B { I64 x; }; class B : A { I64 y; }; I32 main() { return 0; }",
            "inheritance cycle",
        ),
        (
            "class A : A { I64 x; }; I32 main() { return 0; }",
            "inheritance cycle",
        ),
        (
            "class A { I64 x; }; class B : A { I64 x; }; I32 main() { return 0; }",
            "collides with an inherited field",
        ),
        (
            "union U { I64 x; }; class B : U { I64 y; }; I32 main() { return 0; }",
            "only classes can be inherited",
        ),
        (
            "class A { I64 x; }; union U : A { I64 y; }; I32 main() { return 0; }",
            "cannot inherit",
        ),
    ] {
        let err = holyc_compiler::compile_to_c(src).unwrap_err().to_string();
        assert!(err.contains(needle), "src={src} err={err}");
    }
}

#[test]
fn lock_makes_spawn_counter_exact() {
    let (out, _, ok) = compile_and_run(
        r#"
        I64 counter;
        U0 Worker(I64 rounds) {
            I64 i;
            for (i = 0; i < rounds; i++) {
                lock { counter = counter + 1; }
            }
        }
        I32 main() {
            I64 a = Spawn(Worker, 4000);
            I64 b = Spawn(Worker, 4000);
            I64 c = Spawn(Worker, 4000);
            Wait(a); Wait(b); Wait(c);
            lock { lock counter = counter + 1; }
            "%lld\n", counter;
            return 0;
        }
        "#,
    );
    assert!(ok);
    assert_eq!(out, "12001\n");
}

#[test]
fn lock_is_released_by_break_return_and_throw() {
    // If any of these leaked the mutex, the next Spawn worker would hang
    // (recursive mutex: same-thread re-entry would still work, so the
    // check must cross threads).
    let (out, _, ok) = compile_and_run(
        r#"
        I64 counter;
        U0 Bump() { lock { counter = counter + 1; } }
        U0 EarlyReturn() { lock { return; } }
        I32 main() {
            I64 i;
            for (i = 0; i < 3; i++) {
                lock { if (i == 1) break; counter = counter + 10; }
            }
            EarlyReturn();
            try { lock { throw(7); } } catch { "caught %lld\n", except_argv; }
            I64 h = Spawn(Bump);
            Wait(h);
            "%lld\n", counter;
            return 0;
        }
        "#,
    );
    assert!(ok);
    assert_eq!(out, "caught 7\n11\n");
}

#[test]
fn inline_asm_passthrough() {
    let c = holyc_compiler::compile_to_c(
        "I32 main() { asm { \"nop\" \"nop\" } asm(\"nop\"); return 0; }",
    )
    .unwrap();
    assert_eq!(c.matches("__asm__ volatile(\"nop\");").count(), 3, "{c}");
    assert!(
        c.contains("#if defined(__x86_64__) || defined(__aarch64__)"),
        "{c}"
    );
    let (out, _, ok) = compile_and_run("I32 main() { asm { \"nop\" } \"asm ok\\n\"; return 0; }");
    assert!(ok);
    assert_eq!(out, "asm ok\n");
    assert!(holyc_compiler::compile_to_c("I32 main() { asm { } return 0; }").is_err());
    assert!(holyc_compiler::compile_to_c("I32 main() { asm { NOP } return 0; }").is_err());
}

#[test]
fn debug_instrumentation_reports_lines_and_vars() {
    let src = "I64 Add(I64 a, I64 b)\n{\n    I64 sum = a + b;\n    return sum;\n}\nI32 main()\n{\n    F64 ratio = 1.5;\n    U8 *name = \"holy\";\n    I64 total = Add(20, 22);\n    \"%lld %s\\n\", total, name;\n    return 0;\n}\n";
    let c = holyc_compiler::compile_to_c_debug(src).unwrap();
    // Statement lines: return is line 4, the Print is line 11.
    assert!(c.contains("holycc_dbg_hit(4);"), "{c}");
    assert!(c.contains("holycc_dbg_hit(11);"), "{c}");
    assert!(c.contains("holycc_dbg_var(\"a\", (long long)(a));"), "{c}");
    assert!(
        c.contains("holycc_dbg_var(\"sum\", (long long)(sum));"),
        "{c}"
    );
    assert!(
        c.contains("holycc_dbg_var_f(\"ratio\", (double)(ratio));"),
        "{c}"
    );
    assert!(
        c.contains("holycc_dbg_var_s(\"name\", (const char *)(name));"),
        "{c}"
    );
    // Plain codegen has no instrumentation at all.
    let plain = holyc_compiler::compile_to_c(src).unwrap();
    assert!(!plain.contains("holycc_dbg_hit(4);"), "{plain}");
    assert!(!plain.contains("holycc_dbg_var(\""), "{plain}");
}

#[test]
fn debug_build_pauses_at_breakpoint_with_vars() {
    let src =
        "I32 main()\n{\n    I64 total = 20 + 22;\n    \"%lld\\n\", total;\n    return 0;\n}\n";
    let c = holyc_compiler::compile_to_c_debug(src).unwrap();
    let dir = std::env::temp_dir().join(format!("holycc-dbg-{}", std::process::id()));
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
        "{}",
        String::from_utf8_lossy(&build.stderr)
    );
    let mut child = Command::new(&exe)
        .env("HOLYCC_DEBUG", "1")
        .env("HOLYCC_BREAKPOINTS", "4")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(b"c\n").unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("holycc;hit;4"), "debug output: {text:?}");
    assert!(
        text.contains("holycc;var;total;42"),
        "debug output: {text:?}"
    );
    assert!(text.contains("42\n"), "debug output: {text:?}");
}
