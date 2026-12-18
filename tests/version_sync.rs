//! Every derived version string must match Cargo.toml.
#[test]
fn derived_versions_match_cargo_toml() {
    let root = env!("CARGO_MANIFEST_DIR");
    let go =
        std::fs::read_to_string(format!("{root}/tools/workbench/cmd/holyccx/VERSION")).unwrap();
    assert_eq!(
        go.trim(),
        env!("CARGO_PKG_VERSION"),
        "run `python3 scripts/sync_version.py` after bumping Cargo.toml"
    );
}

#[test]
fn no_hardcoded_release_versions_in_tool_sources() {
    let root = env!("CARGO_MANIFEST_DIR");
    let re_like = |s: &str| {
        s.split(|c: char| !(c.is_ascii_digit() || c == '.'))
            .any(|t| {
                t.split('.').count() == 3
                    && t.starts_with("10.")
                    && t.split('.')
                        .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
            })
    };
    for rel in [
        "tools/workbench/cmd/holyccx/main.go",
        "tools/workbench/cmd/holyccx/advanced.go",
    ] {
        let src = std::fs::read_to_string(format!("{root}/{rel}")).unwrap();
        assert!(!re_like(&src), "{rel} hardcodes a version; use `version`");
    }
}
