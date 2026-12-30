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
//! - `POST /api/debug/start`   `{"source":"...","breakpoints":[3,7]}` →
//!   compile with debug instrumentation, spawn, return `{"session": id}`
//! - `GET  /api/debug/poll?session=ID` → drained stdout delta, parsed
//!   TempleOS OSC events (graphics/music), pause state, variables
//! - `POST /api/debug/command` `{"session": id, "command": "step" |
//!   "continue" | "quit"}`
//!
//! Programs run from the editor get `HOLYCC_EDITOR=1` in their
//! environment, which switches on the runtime's TempleOS graphics/music
//! OSC protocol (`ESC ] holycc ; CMD ; args BEL` on stdout). Debug
//! sessions additionally get `HOLYCC_DEBUG=1` and
//! `HOLYCC_BREAKPOINTS=3,7`; the runtime pauses at breakpoints, reports
//! variables over the same OSC channel and reads step/continue/quit
//! commands from stdin. Sessions are capped, finished ones are reaped,
//! and a session with no poll/command activity for 60s is killed.
//!
//! The server binds `127.0.0.1` only: `/api/run` executes code, so it must
//! never be reachable from the network.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex, OnceLock};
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
    ("graphics", include_str!("../examples/graphics.HC")),
    ("music", include_str!("../examples/music.HC")),
    ("oracle", include_str!("../examples/oracle.HC")),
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
    let (status, content_type, body) = if request.too_large {
        (
            413,
            "application/json",
            "{\"ok\":false,\"error\":\"request body too large\"}".to_string(),
        )
    } else {
        route(&request.method, &request.path, &request.body, cc)
    };
    respond(&mut stream, status, content_type, &body);
}

fn route(method: &str, full_path: &str, body: &[u8], cc: &str) -> (u16, &'static str, String) {
    let (path, query) = match full_path.split_once('?') {
        Some((path, query)) => (path, query),
        None => (full_path, ""),
    };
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
        ("POST", "/api/debug/start") => match source_from_body(body) {
            Some(source) => {
                let breakpoints =
                    int_array_field_from_body(body, "breakpoints").unwrap_or_default();
                (
                    200,
                    "application/json",
                    debug_start_json(&source, &breakpoints, cc),
                )
            }
            None => bad_request("expected JSON body {\"source\": \"...\"}"),
        },
        ("GET", "/api/debug/poll") => match query_param(query, "session") {
            Some(session) => debug_poll_json(&session),
            None => bad_request("expected ?session=ID"),
        },
        ("POST", "/api/debug/command") => {
            let session = string_field_from_body(body, "session");
            let command = string_field_from_body(body, "command");
            match (session, command) {
                (Some(session), Some(command)) => debug_command_json(&session, &command),
                _ => bad_request("expected JSON body {\"session\": \"...\", \"command\": \"...\"}"),
            }
        }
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

/// The JSON values the debug API needs: strings and integer arrays.
enum JsonValue {
    Str(String),
    IntArray(Vec<i64>),
    Other,
}

impl JsonReader<'_> {
    fn parse_value(&mut self) -> Option<JsonValue> {
        self.skip_ws();
        match self.peek()? {
            '"' => Some(JsonValue::Str(self.parse_string()?)),
            '[' => {
                self.bump();
                let mut values = Vec::new();
                self.skip_ws();
                if self.peek() == Some(']') {
                    self.bump();
                    return Some(JsonValue::IntArray(values));
                }
                loop {
                    self.skip_ws();
                    let start = self.pos;
                    if self.peek() == Some('-') {
                        self.pos += 1;
                    }
                    while matches!(self.peek(), Some(c) if c.is_ascii_digit()) {
                        self.pos += 1;
                    }
                    let text: String = self.chars[start..self.pos].iter().collect();
                    values.push(text.parse().ok()?);
                    self.skip_ws();
                    match self.bump()? {
                        ',' => continue,
                        ']' => return Some(JsonValue::IntArray(values)),
                        _ => return None,
                    }
                }
            }
            _ => {
                self.skip_value()?;
                Some(JsonValue::Other)
            }
        }
    }
}

/// Extract one field from a JSON object body.
fn parse_json_field(body: &str, field: &str) -> Option<JsonValue> {
    let mut reader = JsonReader::new(body);
    reader.expect('{')?;
    reader.skip_ws();
    if reader.peek() == Some('}') {
        return None;
    }
    loop {
        let key = reader.parse_string()?;
        reader.expect(':')?;
        if key == field {
            return reader.parse_value();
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

fn string_field_from_body(body: &[u8], field: &str) -> Option<String> {
    match parse_json_field(&String::from_utf8_lossy(body), field) {
        Some(JsonValue::Str(value)) => Some(value),
        _ => None,
    }
}

fn int_array_field_from_body(body: &[u8], field: &str) -> Option<Vec<i64>> {
    match parse_json_field(&String::from_utf8_lossy(body), field) {
        Some(JsonValue::IntArray(values)) => Some(values),
        _ => None,
    }
}

/// One `name=value` pair from a query string (values are session ids:
/// plain ASCII, no percent-decoding needed).
fn query_param(query: &str, name: &str) -> Option<String> {
    query.split('&').find_map(|pair| {
        let (key, value) = pair.split_once('=')?;
        (key == name && !value.is_empty()).then(|| value.to_string())
    })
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

/// Compile HolyC source to C. With `debug`, the generated code carries
/// debugger instrumentation (`holycc_dbg_hit` before each statement).
fn compile_source_to_c(source: &str, debug: bool) -> anyhow::Result<String> {
    if !debug {
        return crate::compile_to_c(source);
    }
    let preprocessed = crate::preprocess::preprocess(source)?;
    let tokens = crate::lexer::Lexer::new(&preprocessed).tokenize()?;
    let program = crate::parser::Parser::new(tokens).parse_program()?;
    crate::semantic::validate(&program)?;
    crate::typecheck::validate(&program)?;
    let options = crate::codegen::GenOptions {
        ssa_opt: false,
        debug: true,
    };
    Ok(crate::codegen::generate_with_options(&program, &options).0)
}

/// Compile `source` to a native executable in a fresh temp dir.
/// `Err` is the compile-stage outcome to report to the client.
fn build_executable(source: &str, cc: &str, debug: bool) -> Result<(TempDir, PathBuf), RunOutcome> {
    let c_source =
        compile_source_to_c(source, debug).map_err(|e| compile_failure(format!("{e:#}"), 1))?;
    let dir = TempDir::new()
        .map_err(|e| compile_failure(format!("could not create temp dir: {e}"), 1))?;
    let c_path = dir.0.join("main.c");
    let exe_path = dir.0.join(if cfg!(windows) { "main.exe" } else { "main" });
    std::fs::write(&c_path, &c_source)
        .map_err(|e| compile_failure(format!("could not write generated C: {e}"), 1))?;
    let mut build = Command::new(cc);
    build
        .args(["-std=gnu11", "-w", "-O2"])
        .arg(&c_path)
        .arg("-lm");
    if c_source.contains("holycc_spawn(") || c_source.contains("holycc_lock") {
        build.arg("-pthread");
    }
    let build_output = build
        .arg("-o")
        .arg(&exe_path)
        .output()
        .map_err(|e| compile_failure(format!("could not run C compiler '{cc}': {e}"), 1))?;
    if !build_output.status.success() {
        let mut stderr = String::from_utf8_lossy(&build_output.stderr).into_owned();
        let stdout = String::from_utf8_lossy(&build_output.stdout);
        if !stdout.trim().is_empty() {
            stderr.push_str(&stdout);
        }
        return Err(compile_failure(
            stderr,
            i64::from(build_output.status.code().unwrap_or(1)),
        ));
    }
    Ok((dir, exe_path))
}

fn run_source(source: &str, cc: &str) -> RunOutcome {
    match build_executable(source, cc, false) {
        Ok((_dir, exe_path)) => run_binary(&exe_path),
        Err(outcome) => outcome,
    }
}

fn run_binary(exe_path: &std::path::Path) -> RunOutcome {
    let mut child = match Command::new(exe_path)
        .env("HOLYCC_EDITOR", "1")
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

// ---------------------------------------------------------------------------
// Debug sessions
// ---------------------------------------------------------------------------

const MAX_DEBUG_SESSIONS: usize = 8;
/// A session nobody polls or commands for this long is killed/reaped.
const DEBUG_IDLE_LIMIT: Duration = Duration::from_secs(60);

enum PipeChunk {
    Stdout(Vec<u8>),
    Stderr(Vec<u8>),
}

/// One parsed TempleOS OSC event: `ESC ] holycc ; cmd ; args... BEL`.
struct OscEvent {
    cmd: String,
    args: Vec<String>,
}

#[derive(Default)]
struct DebugState {
    /// Raw stdout bytes not yet consumed (may hold a partial OSC sequence).
    pending: Vec<u8>,
    /// Plain stdout (OSC stripped) accumulated since the last poll.
    stdout_delta: String,
    stderr_delta: String,
    /// Graphics/music/hit events since the last poll.
    events: Vec<OscEvent>,
    /// Variables reported at the current pause.
    vars: Vec<(String, String)>,
    paused: bool,
    line: Option<i64>,
    exit_code: Option<i64>,
    finished_at: Option<Instant>,
    last_activity: Option<Instant>,
}

struct DebugSession {
    child: Mutex<Child>,
    stdin: Mutex<Option<ChildStdin>>,
    chunks: Mutex<mpsc::Receiver<PipeChunk>>,
    state: Mutex<DebugState>,
    // Keeps the executable alive for the session's lifetime.
    _dir: TempDir,
}

fn debug_sessions() -> &'static Mutex<HashMap<String, Arc<DebugSession>>> {
    static SESSIONS: OnceLock<Mutex<HashMap<String, Arc<DebugSession>>>> = OnceLock::new();
    SESSIONS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn get_session(id: &str) -> Option<Arc<DebugSession>> {
    debug_sessions().lock().ok()?.get(id).cloned()
}

/// Kill sessions idle past the limit and reap long-finished ones.
fn sweep_sessions() {
    let Ok(mut sessions) = debug_sessions().lock() else {
        return;
    };
    let now = Instant::now();
    sessions.retain(|_, session| {
        let Ok(state) = session.state.lock() else {
            return false;
        };
        let idle = state
            .last_activity
            .is_some_and(|t| now.duration_since(t) > DEBUG_IDLE_LIMIT);
        if !idle {
            return true;
        }
        if state.exit_code.is_none() {
            if let Ok(mut child) = session.child.lock() {
                let _ = child.kill();
            }
        }
        false
    });
}

fn debug_start_json(source: &str, breakpoints: &[i64], cc: &str) -> String {
    sweep_sessions();
    let (dir, exe_path) = match build_executable(source, cc, true) {
        Ok(built) => built,
        Err(outcome) => {
            return format!(
                "{{\"ok\":false,\"stdout\":\"\",\"stderr\":\"{}\",\"exit_code\":{},\"stage\":\"compile\"}}",
                json_escape(&outcome.stderr),
                outcome.exit_code
            );
        }
    };
    let breakpoint_csv = breakpoints
        .iter()
        .map(i64::to_string)
        .collect::<Vec<_>>()
        .join(",");
    let mut child = match Command::new(&exe_path)
        .env("HOLYCC_EDITOR", "1")
        .env("HOLYCC_DEBUG", "1")
        .env("HOLYCC_BREAKPOINTS", breakpoint_csv)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(child) => child,
        Err(e) => {
            return format!(
                "{{\"ok\":false,\"stdout\":\"\",\"stderr\":\"{}\",\"exit_code\":1,\"stage\":\"run\"}}",
                json_escape(&format!("could not run program: {e}"))
            );
        }
    };
    let (sender, receiver) = mpsc::channel::<PipeChunk>();
    if let Some(mut pipe) = child.stdout.take() {
        let sender = sender.clone();
        std::thread::spawn(move || loop {
            let mut buf = [0u8; 8192];
            match pipe.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    if sender.send(PipeChunk::Stdout(buf[..n].to_vec())).is_err() {
                        break;
                    }
                }
            }
        });
    }
    if let Some(mut pipe) = child.stderr.take() {
        let sender = sender.clone();
        std::thread::spawn(move || loop {
            let mut buf = [0u8; 8192];
            match pipe.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    if sender.send(PipeChunk::Stderr(buf[..n].to_vec())).is_err() {
                        break;
                    }
                }
            }
        });
    }
    drop(sender);
    let stdin = child.stdin.take();
    let session = Arc::new(DebugSession {
        child: Mutex::new(child),
        stdin: Mutex::new(stdin),
        chunks: Mutex::new(receiver),
        state: Mutex::new(DebugState {
            last_activity: Some(Instant::now()),
            ..DebugState::default()
        }),
        _dir: dir,
    });
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let id = format!("dbg-{}-{n}-{nanos}", std::process::id());
    match debug_sessions().lock() {
        Ok(mut sessions) => {
            // Reap finished sessions before enforcing the cap.
            sessions.retain(|_, s| {
                s.state
                    .lock()
                    .map(|state| state.exit_code.is_none())
                    .unwrap_or(false)
            });
            if sessions.len() >= MAX_DEBUG_SESSIONS {
                if let Ok(mut child) = session.child.lock() {
                    let _ = child.kill();
                }
                return "{\"ok\":false,\"error\":\"too many debug sessions\"}".to_string();
            }
            sessions.insert(id.clone(), session);
        }
        Err(_) => return "{\"ok\":false,\"error\":\"session store unavailable\"}".to_string(),
    }
    format!("{{\"ok\":true,\"session\":\"{}\"}}", json_escape(&id))
}

/// Split raw stdout into plain text and holycc OSC events. A trailing
/// partial OSC sequence stays in `pending` for the next chunk.
fn drain_osc(state: &mut DebugState) {
    const PREFIX: &[u8] = b"\x1b]holycc;";
    loop {
        let Some(start) = find_subslice(&state.pending, PREFIX) else {
            // No complete prefix: keep a possible partial prefix at the
            // tail, flush the rest as plain text.
            let keep = (1..PREFIX.len())
                .rev()
                .find(|&k| state.pending.ends_with(&PREFIX[..k]))
                .unwrap_or(0);
            let flush = state.pending.len() - keep;
            let plain: Vec<u8> = state.pending.drain(..flush).collect();
            state
                .stdout_delta
                .push_str(&String::from_utf8_lossy(&plain));
            return;
        };
        let Some(bel) = state.pending[start..].iter().position(|&b| b == 0x07) else {
            // Incomplete sequence: flush plain text before it, wait for more.
            let plain: Vec<u8> = state.pending.drain(..start).collect();
            state
                .stdout_delta
                .push_str(&String::from_utf8_lossy(&plain));
            return;
        };
        let plain: Vec<u8> = state.pending.drain(..start).collect();
        state
            .stdout_delta
            .push_str(&String::from_utf8_lossy(&plain));
        // `pending` now starts at the sequence; `bel` is its BEL offset.
        let sequence: Vec<u8> = state.pending.drain(..bel + 1).collect();
        let body = String::from_utf8_lossy(&sequence[PREFIX.len()..sequence.len() - 1]);
        let mut fields = body.split(';');
        let cmd = fields.next().unwrap_or_default().to_string();
        let args: Vec<String> = fields.map(str::to_string).collect();
        match cmd.as_str() {
            "hit" => {
                state.paused = true;
                state.line = args.first().and_then(|a| a.parse().ok());
                state.vars.clear();
                state.events.push(OscEvent { cmd, args });
            }
            "var" => {
                if args.len() >= 2 {
                    let (name, value) = (args[0].clone(), args[1..].join(";"));
                    if let Some(slot) = state.vars.iter_mut().find(|(n, _)| *n == name) {
                        slot.1 = value;
                    } else {
                        state.vars.push((name, value));
                    }
                }
            }
            _ => state.events.push(OscEvent { cmd, args }),
        }
    }
}

/// Pull every queued pipe chunk into the session state.
fn pump_session(session: &DebugSession) {
    pump_chunks_only(session);
    // Record exit (once), then drain whatever the pipes still hold.
    let exited = session
        .child
        .lock()
        .ok()
        .and_then(|mut child| child.try_wait().ok().flatten());
    if let Some(status) = exited {
        // Reader threads may lag a moment behind process exit; give them
        // a beat, then take whatever they delivered.
        std::thread::sleep(Duration::from_millis(30));
        pump_chunks_only(session);
        if let Ok(mut state) = session.state.lock() {
            if state.exit_code.is_none() {
                state.exit_code = Some(i64::from(status.code().unwrap_or(-1)));
                state.finished_at = Some(Instant::now());
                state.paused = false;
                // Any partial OSC left at exit is plain output now.
                let rest = std::mem::take(&mut state.pending);
                state.stdout_delta.push_str(&String::from_utf8_lossy(&rest));
            }
        }
    }
}

fn pump_chunks_only(session: &DebugSession) {
    if let Ok(chunks) = session.chunks.lock() {
        if let Ok(mut state) = session.state.lock() {
            while let Ok(chunk) = chunks.try_recv() {
                match chunk {
                    PipeChunk::Stdout(bytes) => state.pending.extend_from_slice(&bytes),
                    PipeChunk::Stderr(bytes) => {
                        state
                            .stderr_delta
                            .push_str(&String::from_utf8_lossy(&bytes));
                    }
                }
            }
            drain_osc(&mut state);
        }
    }
}

fn debug_poll_json(id: &str) -> (u16, &'static str, String) {
    let Some(session) = get_session(id) else {
        return (
            404,
            "application/json",
            "{\"ok\":false,\"error\":\"unknown session\"}".to_string(),
        );
    };
    if let Ok(mut state) = session.state.lock() {
        state.last_activity = Some(Instant::now());
    }
    sweep_sessions();
    pump_session(&session);
    let Ok(mut state) = session.state.lock() else {
        return (
            500,
            "application/json",
            "{\"ok\":false,\"error\":\"session state unavailable\"}".to_string(),
        );
    };
    let stdout = std::mem::take(&mut state.stdout_delta);
    let stderr = std::mem::take(&mut state.stderr_delta);
    let events = std::mem::take(&mut state.events);
    let mut events_json = String::from("[");
    for (i, event) in events.iter().enumerate() {
        if i > 0 {
            events_json.push(',');
        }
        let args = event
            .args
            .iter()
            .map(|arg| format!("\"{}\"", json_escape(arg)))
            .collect::<Vec<_>>()
            .join(",");
        events_json.push_str(&format!(
            "{{\"cmd\":\"{}\",\"args\":[{}]}}",
            json_escape(&event.cmd),
            args
        ));
    }
    events_json.push(']');
    let vars_json = state
        .vars
        .iter()
        .map(|(name, value)| {
            format!(
                "{{\"name\":\"{}\",\"value\":\"{}\"}}",
                json_escape(name),
                json_escape(value)
            )
        })
        .collect::<Vec<_>>()
        .join(",");
    let line_json = state
        .line
        .map(|line| line.to_string())
        .unwrap_or_else(|| "null".to_string());
    let exit_json = state
        .exit_code
        .map(|code| code.to_string())
        .unwrap_or_else(|| "null".to_string());
    (
        200,
        "application/json",
        format!(
            "{{\"ok\":true,\"running\":{},\"paused\":{},\"line\":{},\"vars\":[{}],\
             \"stdout\":\"{}\",\"stderr\":\"{}\",\"events\":{},\"exit_code\":{}}}",
            state.exit_code.is_none(),
            state.paused,
            line_json,
            vars_json,
            json_escape(&stdout),
            json_escape(&stderr),
            events_json,
            exit_json
        ),
    )
}

fn debug_command_json(id: &str, command: &str) -> (u16, &'static str, String) {
    let Some(session) = get_session(id) else {
        return (
            404,
            "application/json",
            "{\"ok\":false,\"error\":\"unknown session\"}".to_string(),
        );
    };
    let byte: &[u8] = match command {
        "step" | "s" => b"s\n",
        "continue" | "c" => b"c\n",
        "quit" | "q" => b"q\n",
        _ => return bad_request("command must be \"step\", \"continue\" or \"quit\""),
    };
    if let Ok(mut state) = session.state.lock() {
        state.last_activity = Some(Instant::now());
        if command != "quit" && command != "q" {
            state.paused = false;
            state.line = None;
        }
    }
    let written = session
        .stdin
        .lock()
        .ok()
        .and_then(|mut stdin| {
            let pipe = stdin.as_mut()?;
            pipe.write_all(byte).ok()?;
            pipe.flush().ok()
        })
        .is_some();
    if command == "quit" || command == "q" {
        // The runtime exits on `q`; kill as a backstop if it is stuck
        // somewhere that never reaches a debug hit.
        if let Ok(mut child) = session.child.lock() {
            if matches!(child.try_wait(), Ok(None)) {
                let _ = child.kill();
            }
        }
    }
    (200, "application/json", format!("{{\"ok\":{written}}}"))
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
    fn debug_json_fields_parse() {
        let body = r#"{"source":"x","breakpoints":[3, 7,12],"session":"dbg-1","command":"step"}"#;
        assert_eq!(
            int_array_field_from_body(body.as_bytes(), "breakpoints"),
            Some(vec![3, 7, 12])
        );
        assert_eq!(
            string_field_from_body(body.as_bytes(), "session").as_deref(),
            Some("dbg-1")
        );
        assert_eq!(
            string_field_from_body(body.as_bytes(), "command").as_deref(),
            Some("step")
        );
        assert_eq!(int_array_field_from_body(b"{}", "breakpoints"), None);
        assert_eq!(
            query_param("session=dbg-1&x=2", "session").as_deref(),
            Some("dbg-1")
        );
        assert_eq!(query_param("x=2", "session"), None);
    }

    #[test]
    fn osc_drain_splits_text_events_and_vars() {
        let mut state = DebugState::default();
        state.pending.extend_from_slice(
            b"hello \x1b]holycc;plot;10;20;14\x07world\x1b]holycc;hit;7\x07\
              \x1b]holycc;var;x;42\x07\x1b]holycc;var;s;a b\x07done\n",
        );
        drain_osc(&mut state);
        assert_eq!(state.stdout_delta, "hello worlddone\n");
        assert!(state.paused);
        assert_eq!(state.line, Some(7));
        assert_eq!(
            state.vars,
            vec![
                ("x".to_string(), "42".to_string()),
                ("s".to_string(), "a b".to_string())
            ]
        );
        assert_eq!(state.events.len(), 2);
        assert_eq!(state.events[0].cmd, "plot");
        assert_eq!(state.events[0].args, vec!["10", "20", "14"]);
        assert_eq!(state.events[1].cmd, "hit");
        assert!(state.pending.is_empty());
    }

    #[test]
    fn osc_drain_waits_for_partial_sequences() {
        let mut state = DebugState::default();
        state.pending.extend_from_slice(b"abc\x1b]holycc;plo");
        drain_osc(&mut state);
        assert_eq!(state.stdout_delta, "abc");
        assert_eq!(state.pending, b"\x1b]holycc;plo");
        state.pending.extend_from_slice(b"t;1;2;3\x07xyz\x1b]hol");
        drain_osc(&mut state);
        assert_eq!(state.stdout_delta, "abcxyz");
        assert_eq!(state.events.len(), 1);
        assert_eq!(state.events[0].cmd, "plot");
        assert_eq!(state.pending, b"\x1b]hol");
    }

    #[test]
    fn examples_json_is_well_formed() {
        let json = examples_json();
        assert!(json.starts_with("{\"examples\":[{\"name\":\"hello\""));
        assert!(json.contains("\"name\":\"exceptions\""));
        assert!(json.ends_with("]}"));
    }
}
