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
