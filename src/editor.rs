//! `holycc editor`: a localhost-only web editor served by the compiler
//! binary itself, so the editor and the compiler ship as one program.
//!
//! A tiny hand-rolled HTTP/1.1 server (std only, no new dependencies)
//! serves the embedded Liquid Glass editor page and a small JSON API:
//!
//! - `GET  /`              the editor page (`editor/index.html`, embedded)
//! - `GET  /api/health`    `{"ok":true,"version":"..."}`
//! - `GET  /api/examples`  curated `examples/*.HC`, embedded
//! - `POST /api/check`     `{"source":"..."}` → diagnostics with line/column
//! - `POST /api/run`       `{"source":"..."}` → compile + run (5s timeout)
//!
//! The server binds `127.0.0.1` only: `/api/run` executes code, so it must
//! never be reachable from the network.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// The embedded editor page.
const INDEX_HTML: &str = include_str!("../editor/index.html");

/// Curated examples shipped inside the binary.
const EXAMPLES: &[(&str, &str)] = &[
    ("hello", include_str!("../examples/hello.HC")),
    ("functions", include_str!("../examples/functions.HC")),
    ("loops", include_str!("../examples/loops.HC")),
    ("exceptions", include_str!("../examples/exceptions.HC")),
    ("spawn", include_str!("../examples/spawn.HC")),
    ("shell-style", include_str!("../examples/shell-style.HC")),
    ("features", include_str!("../examples/features.HC")),
];

const MAX_HEADER_BYTES: usize = 64 * 1024;
const MAX_BODY_BYTES: usize = 4 * 1024 * 1024;
const RUN_TIMEOUT: Duration = Duration::from_secs(5);

/// Bind the editor server to `127.0.0.1:port` (port 0 picks a free port).
pub fn bind(port: u16) -> std::io::Result<TcpListener> {
    TcpListener::bind(("127.0.0.1", port))
}

/// Serve editor requests on `listener` forever, one thread per connection.
pub fn serve(listener: TcpListener, cc: &str) -> anyhow::Result<()> {
    for stream in listener.incoming() {
        match stream {
            Ok(stream) => {
                let cc = cc.to_string();
                std::thread::spawn(move || handle_connection(stream, &cc));
            }
            Err(e) => eprintln!("editor: accept failed: {e}"),
        }
    }
    Ok(())
}

/// Run the editor server (the `holycc editor` subcommand).
pub fn run_editor(port: u16, no_open: bool, cc: &str) -> anyhow::Result<()> {
    let listener =
        bind(port).map_err(|e| anyhow::anyhow!("could not bind 127.0.0.1:{port}: {e}"))?;
    let addr: SocketAddr = listener.local_addr()?;
    let url = format!("http://{addr}/");
    println!("✝️  holycc editor {} — {url}", env!("CARGO_PKG_VERSION"));
    println!("    compiler + editor in one binary; Ctrl-C to stop");
    if !no_open {
        open_browser(&url);
    }
    serve(listener, cc)
}

/// Best-effort browser launch; failure is silent (the URL is printed).
fn open_browser(url: &str) {
    let (program, args): (&str, Vec<&str>) = if cfg!(target_os = "macos") {
        ("open", vec![url])
    } else if cfg!(target_os = "windows") {
        ("cmd", vec!["/C", "start", "", url])
    } else {
        ("xdg-open", vec![url])
    };
    let _ = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

// ---------------------------------------------------------------------------
// HTTP plumbing
// ---------------------------------------------------------------------------

struct Request {
    method: String,
    path: String,
    body: Vec<u8>,
    too_large: bool,
}

/// Parse a request head (`METHOD path HTTP/1.1` + headers).
/// Returns `(method, path, content_length)`.
fn parse_request_head(head: &str) -> Option<(String, String, usize)> {
    let mut lines = head.lines();
    let request_line = lines.next()?;
    let mut parts = request_line.split_whitespace();
    let method = parts.next()?.to_string();
    let path = parts.next()?.to_string();
    let mut content_length = 0usize;
    for line in lines {
        if let Some((name, value)) = line.split_once(':') {
            if name.trim().eq_ignore_ascii_case("content-length") {
                content_length = value.trim().parse().ok()?;
            }
        }
    }
    Some((method, path, content_length))
}

fn read_request(stream: &mut TcpStream) -> Option<Request> {
    let mut buf: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 8192];
    let head_end = loop {
        if let Some(pos) = find_subslice(&buf, b"\r\n\r\n") {
            break pos + 4;
        }
        if let Some(pos) = find_subslice(&buf, b"\n\n") {
            break pos + 2;
        }
        if buf.len() > MAX_HEADER_BYTES {
            return None;
        }
        match stream.read(&mut chunk) {
            Ok(0) => return None,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
            Err(_) => return None,
        }
    };
    let head = String::from_utf8_lossy(&buf[..head_end]).into_owned();
    let (method, path, content_length) = parse_request_head(&head)?;
    if content_length > MAX_BODY_BYTES {
        return Some(Request {
            method,
            path,
            body: Vec::new(),
            too_large: true,
        });
    }
    let mut body = buf[head_end..].to_vec();
    while body.len() < content_length {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => body.extend_from_slice(&chunk[..n]),
            Err(_) => break,
        }
    }
    body.truncate(content_length);
    Some(Request {
        method,
        path,
        body,
        too_large: false,
    })
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

fn respond(stream: &mut TcpStream, status: u16, content_type: &str, body: &str) {
    let reason = match status {
        200 => "OK",
        400 => "Bad Request",
        404 => "Not Found",
        405 => "Method Not Allowed",
        413 => "Payload Too Large",
        _ => "Internal Server Error",
    };
    let response = format!(
        "HTTP/1.1 {status} {reason}\r\n\
         Content-Type: {content_type}\r\n\
         Content-Length: {}\r\n\
         Cache-Control: no-store\r\n\
         Connection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(response.as_bytes());
    let _ = stream.flush();
}

fn handle_connection(mut stream: TcpStream, cc: &str) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(15)));
    let Some(request) = read_request(&mut stream) else {
        return;
    };
    let path = request.path.split('?').next().unwrap_or("/").to_string();
    let (status, content_type, body) = if request.too_large {
        (
            413,
            "application/json",
            "{\"ok\":false,\"error\":\"request body too large\"}".to_string(),
        )
    } else {
        route(&request.method, &path, &request.body, cc)
    };
    respond(&mut stream, status, content_type, &body);
}

fn route(method: &str, path: &str, body: &[u8], cc: &str) -> (u16, &'static str, String) {
    match (method, path) {
        ("GET", "/") => (200, "text/html; charset=utf-8", INDEX_HTML.to_string()),
        ("GET", "/api/health") => (
            200,
            "application/json",
            format!(
                "{{\"ok\":true,\"version\":\"{}\"}}",
                env!("CARGO_PKG_VERSION")
            ),
        ),
        ("GET", "/api/examples") => (200, "application/json", examples_json()),
        ("POST", "/api/check") => match source_from_body(body) {
            Some(source) => (200, "application/json", check_json(&source)),
            None => bad_request("expected JSON body {\"source\": \"...\"}"),
        },
        ("POST", "/api/run") => match source_from_body(body) {
            Some(source) => (200, "application/json", run_json(&source, cc)),
            None => bad_request("expected JSON body {\"source\": \"...\"}"),
        },
        ("GET", _) | ("POST", _) => (
            404,
            "application/json",
            "{\"ok\":false,\"error\":\"not found\"}".to_string(),
        ),
        _ => (
            405,
            "application/json",
            "{\"ok\":false,\"error\":\"method not allowed\"}".to_string(),
        ),
    }
}

fn bad_request(message: &str) -> (u16, &'static str, String) {
    (
        400,
        "application/json",
        format!("{{\"ok\":false,\"error\":\"{}\"}}", json_escape(message)),
    )
}

// ---------------------------------------------------------------------------
// JSON (hand-rolled: escape + just enough parsing for {"source": "..."})
// ---------------------------------------------------------------------------

/// Escape a string for inclusion in a JSON string value.
pub fn json_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0c}' => out.push_str("\\f"),
            c if c.is_control() => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

/// A tiny JSON reader, just enough to pull one string field out of an
/// object while correctly skipping any other values.
struct JsonReader<'a> {
    chars: Vec<char>,
    pos: usize,
    _marker: std::marker::PhantomData<&'a ()>,
}

impl JsonReader<'_> {
    fn new(text: &str) -> Self {
        JsonReader {
            chars: text.chars().collect(),
            pos: 0,
            _marker: std::marker::PhantomData,
        }
    }

    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn bump(&mut self) -> Option<char> {
        let ch = self.peek()?;
        self.pos += 1;
        Some(ch)
    }

    fn skip_ws(&mut self) {
        while matches!(self.peek(), Some(c) if c.is_whitespace()) {
            self.pos += 1;
        }
    }

    fn expect(&mut self, want: char) -> Option<()> {
        self.skip_ws();
        if self.bump() == Some(want) {
            Some(())
        } else {
            None
        }
    }

    fn parse_string(&mut self) -> Option<String> {
        self.skip_ws();
        if self.bump()? != '"' {
            return None;
        }
        let mut out = String::new();
        loop {
            match self.bump()? {
                '"' => return Some(out),
                '\\' => match self.bump()? {
                    '"' => out.push('"'),
                    '\\' => out.push('\\'),
                    '/' => out.push('/'),
                    'b' => out.push('\u{08}'),
                    'f' => out.push('\u{0c}'),
                    'n' => out.push('\n'),
                    'r' => out.push('\r'),
                    't' => out.push('\t'),
                    'u' => {
                        let first = self.parse_hex4()?;
                        if (0xD800..0xDC00).contains(&first) {
                            // High surrogate: expect a low surrogate pair.
                            if self.bump()? == '\\' && self.bump()? == 'u' {
                                let second = self.parse_hex4()?;
                                if (0xDC00..0xE000).contains(&second) {
                                    let code =
                                        0x10000 + ((first - 0xD800) << 10) + (second - 0xDC00);
                                    out.push(char::from_u32(code)?);
                                } else {
                                    return None;
                                }
                            } else {
                                return None;
                            }
                        } else {
                            out.push(char::from_u32(first)?);
                        }
                    }
                    _ => return None,
                },
                ch => out.push(ch),
            }
        }
    }

    fn parse_hex4(&mut self) -> Option<u32> {
        let mut value = 0u32;
        for _ in 0..4 {
            value = value * 16 + self.bump()?.to_digit(16)?;
        }
        Some(value)
    }

    /// Skip any JSON value (string, number, literal, object, array).
    fn skip_value(&mut self) -> Option<()> {
        self.skip_ws();
        match self.peek()? {
            '"' => {
                self.parse_string()?;
            }
            '{' => {
                self.bump();
                self.skip_ws();
                if self.peek() == Some('}') {
                    self.bump();
                    return Some(());
                }
                loop {
                    self.parse_string()?;
                    self.expect(':')?;
                    self.skip_value()?;
                    self.skip_ws();
                    match self.bump()? {
                        ',' => continue,
                        '}' => return Some(()),
                        _ => return None,
                    }
                }
            }
            '[' => {
                self.bump();
                self.skip_ws();
                if self.peek() == Some(']') {
                    self.bump();
                    return Some(());
                }
                loop {
                    self.skip_value()?;
                    self.skip_ws();
                    match self.bump()? {
                        ',' => continue,
                        ']' => return Some(()),
                        _ => return None,
                    }
                }
            }
            _ => {
                // number / true / false / null: read to a delimiter.
                let start = self.pos;
                while matches!(self.peek(), Some(c) if !matches!(c, ',' | '}' | ']' | ' ' | '\t' | '\n' | '\r'))
                {
                    self.pos += 1;
                }
                if self.pos == start {
                    return None;
                }
            }
        }
        Some(())
    }
}

/// Extract the `"source"` string field from a JSON object body.
pub fn parse_source_field(body: &str) -> Option<String> {
    let mut reader = JsonReader::new(body);
    reader.expect('{')?;
    reader.skip_ws();
    if reader.peek() == Some('}') {
        return None;
    }
    loop {
        let key = reader.parse_string()?;
        reader.expect(':')?;
        if key == "source" {
            return reader.parse_string();
        }
        reader.skip_value()?;
        reader.skip_ws();
        match reader.bump()? {
            ',' => continue,
            '}' => return None,
            _ => return None,
        }
    }
}

fn source_from_body(body: &[u8]) -> Option<String> {
    parse_source_field(&String::from_utf8_lossy(body))
}

// ---------------------------------------------------------------------------
// API handlers
// ---------------------------------------------------------------------------

fn examples_json() -> String {
    let mut out = String::from("{\"examples\":[");
    for (i, (name, source)) in EXAMPLES.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str(&format!(
            "{{\"name\":\"{}\",\"source\":\"{}\"}}",
            json_escape(name),
            json_escape(source)
        ));
    }
    out.push_str("]}");
    out
}

/// Run the frontend + semantic + type checks; `Err` carries the diagnostic.
fn check_source(source: &str) -> anyhow::Result<()> {
    let preprocessed = crate::preprocess::preprocess(source)?;
    let tokens = crate::lexer::Lexer::new(&preprocessed).tokenize()?;
    let program = crate::parser::Parser::new(tokens).parse_program()?;
    crate::semantic::validate(&program)?;
    crate::typecheck::validate(&program)?;
    Ok(())
}

/// Pull `(line, column)` out of a diagnostic message. Compiler errors are
/// mostly `line N: ...` (or `... on line N`); column defaults to 1.
fn diagnostic_position(message: &str) -> (u64, u64) {
    fn number_after(text: &str, needle: &str) -> Option<u64> {
        let start = text.find(needle)? + needle.len();
        let digits: String = text[start..]
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .collect();
        digits.parse().ok()
    }
    let line = number_after(message, "line ").unwrap_or(1).max(1);
    let column = number_after(message, "column ")
        .or_else(|| number_after(message, "col "))
        .unwrap_or(1)
        .max(1);
    (line, column)
}

fn check_json(source: &str) -> String {
    match check_source(source) {
        Ok(()) => "{\"ok\":true,\"diagnostics\":[]}".to_string(),
        Err(e) => {
            let message = format!("{e:#}");
            let (line, column) = diagnostic_position(&message);
            format!(
                "{{\"ok\":false,\"diagnostics\":[{{\"line\":{line},\"column\":{column},\
                 \"message\":\"{}\",\"severity\":\"error\"}}]}}",
                json_escape(&message)
            )
        }
    }
}

struct RunOutcome {
    ok: bool,
    stdout: String,
    stderr: String,
    exit_code: i64,
    stage: &'static str,
}

fn run_json(source: &str, cc: &str) -> String {
    let outcome = run_source(source, cc);
    format!(
        "{{\"ok\":{},\"stdout\":\"{}\",\"stderr\":\"{}\",\"exit_code\":{},\"stage\":\"{}\"}}",
        outcome.ok,
        json_escape(&outcome.stdout),
        json_escape(&outcome.stderr),
        outcome.exit_code,
        outcome.stage
    )
}

/// A unique temp directory that removes itself on drop.
struct TempDir(PathBuf);

impl TempDir {
    fn new() -> std::io::Result<TempDir> {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir =
            std::env::temp_dir().join(format!("holycc-editor-{}-{n}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&dir)?;
        Ok(TempDir(dir))
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn compile_failure(stderr: String, exit_code: i64) -> RunOutcome {
    RunOutcome {
        ok: false,
        stdout: String::new(),
        stderr,
        exit_code,
        stage: "compile",
    }
}

fn run_source(source: &str, cc: &str) -> RunOutcome {
    let c_source = match crate::compile_to_c(source) {
        Ok(c) => c,
        Err(e) => return compile_failure(format!("{e:#}"), 1),
    };
    let dir = match TempDir::new() {
        Ok(dir) => dir,
        Err(e) => return compile_failure(format!("could not create temp dir: {e}"), 1),
    };
    let c_path = dir.0.join("main.c");
    let exe_path = dir.0.join(if cfg!(windows) { "main.exe" } else { "main" });
    if let Err(e) = std::fs::write(&c_path, &c_source) {
        return compile_failure(format!("could not write generated C: {e}"), 1);
    }
    let mut build = Command::new(cc);
    build
        .args(["-std=gnu11", "-w", "-O2"])
        .arg(&c_path)
        .arg("-lm");
    if c_source.contains("holycc_spawn(") {
        build.arg("-pthread");
    }
    let build_output = build.arg("-o").arg(&exe_path).output();
    let build_output = match build_output {
        Ok(output) => output,
        Err(e) => {
            return compile_failure(format!("could not run C compiler '{cc}': {e}"), 1);
        }
    };
    if !build_output.status.success() {
        let mut stderr = String::from_utf8_lossy(&build_output.stderr).into_owned();
        let stdout = String::from_utf8_lossy(&build_output.stdout);
        if !stdout.trim().is_empty() {
            stderr.push_str(&stdout);
        }
        return compile_failure(stderr, i64::from(build_output.status.code().unwrap_or(1)));
    }
    run_binary(&exe_path)
}

fn run_binary(exe_path: &std::path::Path) -> RunOutcome {
    let mut child = match Command::new(exe_path)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(child) => child,
        Err(e) => {
            return RunOutcome {
                ok: false,
                stdout: String::new(),
                stderr: format!("could not run program: {e}"),
                exit_code: 1,
                stage: "run",
            };
        }
    };
    // Drain both pipes on threads so a chatty program cannot deadlock us.
    let stdout_thread = child.stdout.take().map(|mut pipe| {
        std::thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = pipe.read_to_end(&mut buf);
            buf
        })
    });
    let stderr_thread = child.stderr.take().map(|mut pipe| {
        std::thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = pipe.read_to_end(&mut buf);
            buf
        })
    });
    let deadline = Instant::now() + RUN_TIMEOUT;
    let mut timed_out = false;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) => {
                if Instant::now() >= deadline {
                    timed_out = true;
                    let _ = child.kill();
                    break child.wait().ok();
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(_) => break None,
        }
    };
    let stdout = stdout_thread
        .and_then(|t| t.join().ok())
        .unwrap_or_default();
    let stderr = stderr_thread
        .and_then(|t| t.join().ok())
        .unwrap_or_default();
    let mut stderr = String::from_utf8_lossy(&stderr).into_owned();
    if timed_out {
        if !stderr.is_empty() && !stderr.ends_with('\n') {
            stderr.push('\n');
        }
        stderr.push_str(&format!(
            "program timed out after {}s and was killed",
            RUN_TIMEOUT.as_secs()
        ));
    }
    let exit_code = if timed_out {
        -1
    } else {
        i64::from(status.and_then(|s| s.code()).unwrap_or(-1))
    };
    RunOutcome {
        ok: !timed_out && status.is_some_and(|s| s.success()),
        stdout: String::from_utf8_lossy(&stdout).into_owned(),
        stderr,
        exit_code,
        stage: "run",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_escape_round_trips_through_source_field() {
        let source = "I32 main() { Print(\"hi\\n\"); return 0; } // \"quoted\" \\ tab\t";
        let body = format!("{{\"source\":\"{}\"}}", json_escape(source));
        assert_eq!(parse_source_field(&body).as_deref(), Some(source));
    }

    #[test]
    fn json_unescape_handles_unicode_and_surrogates() {
        // \u0041 = 'A', \ud83d\ude00 = 😀, plus every short escape.
        let body = r#"{"other":[1,{"x":"y"},true,null],"source":"A😀\n\"\\\/\b\f\r\t"}"#;
        assert_eq!(
            parse_source_field(body).as_deref(),
            Some("A😀\n\"\\/\u{08}\u{0c}\r\t")
        );
    }

    #[test]
    fn json_source_field_rejects_garbage() {
        assert_eq!(parse_source_field("not json"), None);
        assert_eq!(parse_source_field("{}"), None);
        assert_eq!(parse_source_field(r#"{"source":42}"#), None);
        assert_eq!(parse_source_field(r#"{"source":"unterminated}"#), None);
    }

    #[test]
    fn request_head_parsing() {
        let head = "POST /api/run?x=1 HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: 17\r\n";
        assert_eq!(
            parse_request_head(head),
            Some(("POST".to_string(), "/api/run?x=1".to_string(), 17))
        );
        assert_eq!(
            parse_request_head("GET / HTTP/1.1\r\n"),
            Some(("GET".to_string(), "/".to_string(), 0))
        );
        assert_eq!(parse_request_head(""), None);
    }

    #[test]
    fn diagnostic_position_extraction() {
        assert_eq!(diagnostic_position("line 7: expected type"), (7, 1));
        assert_eq!(
            diagnostic_position("unexpected character 'x' on line 3"),
            (3, 1)
        );
        assert_eq!(diagnostic_position("line 2, column 5: nope"), (2, 5));
        assert_eq!(diagnostic_position("duplicate function 'Foo'"), (1, 1));
    }

    #[test]
    fn check_json_reports_ok_and_errors() {
        let ok = check_json("I32 main() { return 0; }");
        assert_eq!(ok, "{\"ok\":true,\"diagnostics\":[]}");
        let bad = check_json("I32 main() {\n  Print(\"oops);\n}\n");
        assert!(bad.contains("\"ok\":false"), "{bad}");
        assert!(bad.contains("\"line\":2"), "{bad}");
        assert!(bad.contains("\"severity\":\"error\""), "{bad}");
    }

    #[test]
    fn examples_json_is_well_formed() {
        let json = examples_json();
        assert!(json.starts_with("{\"examples\":[{\"name\":\"hello\""));
        assert!(json.contains("\"name\":\"exceptions\""));
        assert!(json.ends_with("]}"));
    }
}
