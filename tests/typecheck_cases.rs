use holyc_compiler::compile_to_c;

fn ok(src: &str) {
    if let Err(e) = compile_to_c(src) {
        panic!("expected success, got: {e}\n{src}");
    }
}
fn err(src: &str) -> String {
    match compile_to_c(src) {
        Ok(_) => panic!("expected an error for:\n{src}"),
        Err(e) => e.to_string(),
    }
}

#[test]
fn string_literal_initialises_u8_array_when_it_fits() {
    ok("U0 Main() { U8 buf[8] = \"abc\"; Print(\"%s\\n\", buf); }");
    ok("U8 g[4] = \"abc\";\nU0 Main() { Print(\"%s\\n\", g); }");
}

#[test]
fn string_literal_too_long_for_array_is_rejected() {
    assert!(err("U0 Main() { U8 buf[2] = \"abcdef\"; }").contains("incompatible"));
}

#[test]
fn string_literal_cannot_initialise_non_byte_array() {
    err("U0 Main() { I64 xs[4] = \"abc\"; }");
}

#[test]
fn pointer_and_integer_rules() {
    ok("U0 Main() { U8 *p = \"hi\"; I64 n = 3; U8 *q = p + n; Print(\"%s\", q); }");
    err("U0 Main() { I64 n = \"hi\"; }");
}

#[test]
fn numeric_conversions_are_allowed() {
    ok("U0 Main() { F64 x = 3; I64 y = 2.5; U8 z = 300; Print(\"%f %d %d\", x, y, z); }");
}

#[test]
fn bitwise_operators_require_integers() {
    err("U0 Main() { F64 x = 1.5; I64 y = x & 3; }");
}

#[test]
fn void_function_cannot_return_value_and_vice_versa() {
    err("U0 F() { return 1; }\nU0 Main() { F(); }");
    err("I64 F() { return; }\nU0 Main() { F(); }");
}

#[test]
fn user_function_may_shadow_runtime_macro() {
    let c = compile_to_c(
        "I64 Swap(I64 a, I64 b) { return b; }\nU0 Main() { Print(\"%d\", Swap(1, 2)); }",
    )
    .unwrap();
    assert!(c.contains("#undef Swap"));
}

#[test]
fn named_sizeof_and_unknown_cast_types_are_checked() {
    ok("class Point { I64 x; }; U0 Main() { I64 size = sizeof(Point); }");
    err("U0 Main() { I64 x = (MissingType)1; }");
}

#[test]
fn compatibility_doc_only_lists_helpers_the_runtime_provides() {
    let root = env!("CARGO_MANIFEST_DIR");
    let doc = std::fs::read_to_string(format!("{root}/HOLYC_COMPATIBILITY.md")).unwrap();
    let header = holyc_compiler::runtime::PRELUDE;
    let line = doc
        .lines()
        .find(|l| l.contains("additionally provides"))
        .expect("compatibility doc has the runtime helper list");
    let names: Vec<&str> = line.split('`').skip(1).step_by(2).collect();
    assert!(names.len() >= 5);
    for name in names {
        assert!(
            header.contains(name),
            "`{name}` is documented but missing from the runtime"
        );
    }
}
