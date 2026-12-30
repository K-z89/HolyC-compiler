//! Integration tests for `holycc editor`: start the real server on an
//! ephemeral port and talk HTTP to it.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::OnceLock;
use std::time::Duration;

use holyc_compiler::editor;

/// Start the editor server once for the whole test binary; return its port.
fn server_port() -> u16 {
    static PORT: OnceLock<u16> = OnceLock::new();
    *PORT.get_or_init(|| {
        let listener = editor::bind(0).expect("bind ephemeral port");
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let _ = editor::serve(listener, "cc");
        });
        port
    })
}

fn request(method: &str, path: &str, body: Option<&str>) -> (u16, String) {
    let mut stream = TcpStream::connect(("127.0.0.1", server_port())).expect("connect");
    stream
        .set_read_timeout(Some(Duration::from_secs(20)))
        .unwrap();
    let body = body.unwrap_or("");
    let request = format!(
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1\r\n\
         Content-Type: application/json\r\nContent-Length: {}\r\n\
         Connection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(request.as_bytes()).unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).unwrap();
    let status: u16 = response
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let body = response
        .split_once("\r\n\r\n")
        .map(|(_, b)| b.to_string())
        .unwrap_or_default();
    (status, body)
}

fn json_body(source: &str) -> String {
    format!("{{\"source\":\"{}\"}}", editor::json_escape(source))
}

#[test]
fn health_reports_version() {
    let (status, body) = request("GET", "/api/health", None);
    assert_eq!(status, 200);
    assert!(body.contains("\"ok\":true"), "{body}");
    assert!(
        body.contains(&format!("\"version\":\"{}\"", env!("CARGO_PKG_VERSION"))),
        "{body}"
    );
}

#[test]
fn index_serves_editor_page() {
    let (status, body) = request("GET", "/", None);
    assert_eq!(status, 200);
    assert!(body.to_lowercase().contains("<html"), "no html in page");
}

#[test]
fn examples_are_listed() {
    let (status, body) = request("GET", "/api/examples", None);
    assert_eq!(status, 200);
    assert!(body.contains("\"name\":\"hello\""), "{body}");
    assert!(body.contains("\"name\":\"exceptions\""), "{body}");
}

#[test]
fn check_accepts_good_source_and_flags_bad() {
    let (status, body) = request(
        "POST",
        "/api/check",
        Some(&json_body("I32 main() { return 0; }")),
    );
    assert_eq!(status, 200);
    assert!(body.contains("\"ok\":true"), "{body}");

    let (status, body) = request(
        "POST",
        "/api/check",
        Some(&json_body("I32 main() {\n  Print(\"oops);\n}\n")),
    );
    assert_eq!(status, 200);
    assert!(body.contains("\"ok\":false"), "{body}");
    assert!(body.contains("\"line\":2"), "{body}");
    assert!(body.contains("\"severity\":\"error\""), "{body}");
}

#[test]
fn run_compiles_and_executes_hello() {
    let source = "I32 main()\n{\n    Print(\"Hello, editor!\\n\");\n    return 0;\n}\n";
    let (status, body) = request("POST", "/api/run", Some(&json_body(source)));
    assert_eq!(status, 200);
    assert!(body.contains("\"ok\":true"), "{body}");
    assert!(body.contains("Hello, editor!"), "{body}");
    assert!(body.contains("\"exit_code\":0"), "{body}");
    assert!(body.contains("\"stage\":\"run\""), "{body}");
}

#[test]
fn run_reports_compile_errors() {
    let (status, body) = request(
        "POST",
        "/api/run",
        Some(&json_body("I32 main() { return UndefinedThing; }")),
    );
    assert_eq!(status, 200);
    assert!(body.contains("\"ok\":false"), "{body}");
    assert!(body.contains("\"stage\":\"compile\""), "{body}");
}

#[test]
fn unknown_route_is_404() {
    let (status, _) = request("GET", "/api/nope", None);
    assert_eq!(status, 404);
}

#[test]
fn run_emits_templeos_graphics_osc() {
    // /api/run sets HOLYCC_EDITOR=1, so Gr* calls reach stdout as OSC.
    let source = "I32 main()\n{\n    GrClear(LTBLUE);\n    GrPlot(10, 20, YELLOW);\n    Play(\"C4 E4 G4\");\n    Print(\"drawn\\n\");\n    return 0;\n}\n";
    let (status, body) = request("POST", "/api/run", Some(&json_body(source)));
    assert_eq!(status, 200);
    assert!(body.contains("\\u001b]holycc;clear;9\\u0007"), "{body}");
    assert!(
        body.contains("\\u001b]holycc;plot;10;20;14\\u0007"),
        "{body}"
    );
    assert!(
        body.contains("\\u001b]holycc;play;C4 E4 G4\\u0007"),
        "{body}"
    );
    assert!(body.contains("drawn"), "{body}");
}

/// Pull `"session":"..."` out of a debug/start response.
fn session_id(body: &str) -> String {
    let start = body.find("\"session\":\"").expect("session id") + "\"session\":\"".len();
    let rest = &body[start..];
    rest[..rest.find('"').expect("session id end")].to_string()
}

/// Poll until `needle` appears in the response (or panic after ~15s).
fn poll_until(session: &str, needle: &str) -> String {
    let deadline = std::time::Instant::now() + Duration::from_secs(15);
    let mut last = String::new();
    let mut accumulated = String::new();
    while std::time::Instant::now() < deadline {
        let (status, body) = request("GET", &format!("/api/debug/poll?session={session}"), None);
        assert_eq!(status, 200, "{body}");
        accumulated.push_str(&body);
        last = body;
        if accumulated.contains(needle) {
            return accumulated;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    panic!("timed out waiting for {needle:?}; last poll: {last}");
}

fn debug_command(session: &str, command: &str) {
    let body = format!("{{\"session\":\"{session}\",\"command\":\"{command}\"}}");
    let (status, response) = request("POST", "/api/debug/command", Some(&body));
    assert_eq!(status, 200, "{response}");
    assert!(response.contains("\"ok\":true"), "{response}");
}

#[test]
fn debug_session_pauses_steps_and_finishes() {
    // Line 4 is the breakpoint: x is still 41 there; stepping to line 5
    // shows x == 42; continuing runs to a clean exit.
    let source = "I32 main()\n{\n    I64 x = 41;\n    x = x + 1;\n    Print(\"x=%lld\\n\", x);\n    return 0;\n}\n";
    let body = format!(
        "{{\"source\":\"{}\",\"breakpoints\":[4]}}",
        editor::json_escape(source)
    );
    let (status, response) = request("POST", "/api/debug/start", Some(&body));
    assert_eq!(status, 200, "{response}");
    assert!(response.contains("\"ok\":true"), "{response}");
    let session = session_id(&response);

    let paused = poll_until(&session, "\"paused\":true");
    assert!(paused.contains("\"line\":4"), "{paused}");
    assert!(
        paused.contains("\"name\":\"x\",\"value\":\"41\""),
        "{paused}"
    );

    debug_command(&session, "step");
    let stepped = poll_until(&session, "\"line\":5");
    assert!(
        stepped.contains("\"name\":\"x\",\"value\":\"42\""),
        "{stepped}"
    );

    debug_command(&session, "continue");
    let finished = poll_until(&session, "\"exit_code\":0");
    assert!(finished.contains("x=42"), "{finished}");
    assert!(finished.contains("\"running\":false"), "{finished}");
}

#[test]
fn debug_start_reports_compile_errors_and_unknown_sessions() {
    let body = format!(
        "{{\"source\":\"{}\",\"breakpoints\":[1]}}",
        editor::json_escape("I32 main() { return UndefinedThing; }")
    );
    let (status, response) = request("POST", "/api/debug/start", Some(&body));
    assert_eq!(status, 200, "{response}");
    assert!(response.contains("\"ok\":false"), "{response}");
    assert!(response.contains("\"stage\":\"compile\""), "{response}");

    let (status, _) = request("GET", "/api/debug/poll?session=nope", None);
    assert_eq!(status, 404);
    let (status, _) = request(
        "POST",
        "/api/debug/command",
        Some("{\"session\":\"nope\",\"command\":\"step\"}"),
    );
    assert_eq!(status, 404);
}
