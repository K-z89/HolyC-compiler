//! Minimal HolyC preprocessor.
//!
//! Supported directives (each must start its line):
//! `#define NAME replacement`, `#undef NAME`, `#ifdef NAME`, `#ifndef NAME`,
//! `#else`, `#endif` and `#include "file.HC"` (treated as `import "file.HC";`).
//!
//! Object-like and fixed/variadic function-like macros are supported, including
//! `#param` stringification and `a ## b` token pasting in macro bodies. Substitution
//! is token-aware: literals and comments are never changed. Expansion is bounded.
//! Every directive line is replaced by an empty line (or the generated
//! `import` statement), so line numbers in later diagnostics stay correct.
use anyhow::{bail, Result};
use std::collections::HashMap;

fn split_source_lines(source: &str) -> Vec<&str> {
    let bytes = source.as_bytes();
    let mut lines = Vec::new();
    let mut start = 0;
    let mut i = 0;
    while i < bytes.len() {
        if matches!(bytes[i], b'\n' | b'\r') {
            lines.push(&source[start..i]);
            if bytes[i] == b'\r' && bytes.get(i + 1) == Some(&b'\n') {
                i += 1;
            }
            i += 1;
            start = i;
        } else {
            i += 1;
        }
    }
    if start < source.len() {
        lines.push(&source[start..]);
    }
    lines
}

pub fn source_line_count(source: &str) -> usize {
    split_source_lines(source).len()
}

fn is_ident_start(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_'
}

fn is_ident_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

fn line_number_at(chars: &[char], offset: usize, first_line: usize) -> usize {
    first_line + chars[..offset].iter().filter(|&&c| c == '\n').count()
}

/// Applies the preprocessor to `source` and returns the transformed text.
pub fn preprocess(source: &str) -> Result<String> {
    let mut macros: HashMap<String, String> = HashMap::new();
    let mut function_macros: HashMap<String, (Vec<String>, bool, String)> = HashMap::new();
    // One entry per open conditional: (currently active, a branch was taken, else seen).
    let mut stack: Vec<(bool, bool, bool)> = Vec::new();
    let mut out = String::with_capacity(source.len());
    let mut in_block_comment = false;
    let mut function_in_block_comment = false;

    // Collect source into lines, then merge continuation lines for macro
    // invocations. The merged logical line keeps embedded newlines so that
    // line numbers in `out` still match `source` (one '\n' per source line).
    let raw_lines = split_source_lines(source);
    let mut idx = 0usize;
    let total_lines = raw_lines.len();

    while idx < total_lines {
        let line_no = idx + 1;
        let active = stack.iter().all(|f| f.0);
        let trimmed = raw_lines[idx].trim_start();

        // A directive line is never merged with following lines.
        if !in_block_comment && trimmed.starts_with('#') {
            let body = trimmed[1..].trim();
            let (directive, rest) = match body.find(char::is_whitespace) {
                Some(p) => (&body[..p], body[p..].trim()),
                None => (body, ""),
            };
            let cleaned;
            let rest = if directive == "define" {
                cleaned = strip_line_comment(rest);
                cleaned.as_str()
            } else if matches!(directive, "undef" | "ifdef" | "ifndef") {
                cleaned = strip_trailing_comment(rest);
                cleaned.as_str()
            } else {
                rest
            };
            match directive {
                "define" => {
                    if active {
                        let (name, params, variadic, value) = parse_macro_definition(rest)
                            .ok_or_else(|| anyhow::anyhow!("line {line_no}: malformed #define"))?;
                        if let Some(params) = params {
                            function_macros.insert(name, (params, variadic, value));
                            macros.remove(
                                rest.split(|c: char| c == '(' || c.is_whitespace())
                                    .next()
                                    .unwrap_or(""),
                            );
                        } else {
                            function_macros.remove(&name);
                            macros.insert(name, value);
                        }
                    }
                }
                "undef" => {
                    if active {
                        macros.remove(rest);
                        function_macros.remove(rest);
                    }
                }
                "ifdef" | "ifndef" => {
                    if rest.is_empty() {
                        bail!("line {line_no}: #{directive} requires a name");
                    }
                    let defined = macros.contains_key(rest) || function_macros.contains_key(rest);
                    let cond = if directive == "ifdef" {
                        defined
                    } else {
                        !defined
                    };
                    stack.push((cond, cond, false));
                }
                "else" => {
                    let Some(top) = stack.last_mut() else {
                        bail!("line {line_no}: #else without matching #ifdef/#ifndef")
                    };
                    if top.2 {
                        bail!("line {line_no}: duplicate #else");
                    }
                    top.2 = true;
                    top.0 = !top.1;
                    top.1 = true;
                }
                "endif" => {
                    if stack.pop().is_none() {
                        bail!("line {line_no}: #endif without matching #ifdef/#ifndef");
                    }
                }
                "error" => {
                    if active {
                        bail!("line {line_no}: #error {}", rest);
                    }
                }
                "include" => {
                    if active {
                        if rest.len() >= 2 && rest.starts_with('"') && rest.ends_with('"') {
                            out.push_str(&format!("import {};", rest));
                        } else {
                            bail!("line {line_no}: #include expects a quoted file name");
                        }
                    }
                }
                other => bail!("line {line_no}: unknown preprocessor directive '#{other}'"),
            }
            out.push('\n');
            idx += 1;
            continue;
        }

        if !active {
            // Keep block-comment state accurate even in skipped regions.
            update_block_state(raw_lines[idx], &mut in_block_comment);
            out.push('\n');
            idx += 1;
            continue;
        }

        // Try to merge continuation lines if this line opens a macro call that
        // is not closed on the same line. We only merge when an identifier
        // followed by '(' appears whose matching ')' is missing.
        let mut logical = raw_lines[idx].to_string();
        let mut consumed = 1usize;
        while needs_more_lines(&logical, &function_macros) && idx + consumed < total_lines {
            logical.push('\n');
            logical.push_str(raw_lines[idx + consumed]);
            consumed += 1;
        }

        let object_expanded = substitute_line(&logical, &macros, &mut in_block_comment);
        let expanded = expand_function_macros(
            &object_expanded,
            &function_macros,
            0,
            &mut function_in_block_comment,
            line_no,
        )?;
        out.push_str(&expanded);
        // Emit one newline per source line consumed (to keep line numbers).
        for _ in 0..consumed {
            out.push('\n');
        }
        idx += consumed;
    }

    if !stack.is_empty() {
        bail!("unterminated #ifdef/#ifndef: missing #endif");
    }
    Ok(out)
}

/// Returns true if `line` looks like it contains an unclosed macro-invocation
/// argument list. Only function-like macros defined in the current translation
/// unit are considered. This is a heuristic: it looks for an identifier that
/// is a known function-like macro followed (ignoring whitespace) by '(' and
/// checks whether the parentheses balance on the same line.
fn needs_more_lines(
    line: &str,
    function_macros: &HashMap<String, (Vec<String>, bool, String)>,
) -> bool {
    let chars: Vec<char> = line.chars().collect();
    let mut i = 0;
    let mut in_block = false;
    while i < chars.len() {
        if in_block {
            if chars[i] == '*' && chars.get(i + 1) == Some(&'/') {
                in_block = false;
                i += 2;
            } else {
                i += 1;
            }
            continue;
        }
        if chars[i] == '"' || chars[i] == '\'' {
            let q = chars[i];
            i += 1;
            while i < chars.len() {
                if chars[i] == '\\' && i + 1 < chars.len() {
                    i += 2;
                    continue;
                }
                if chars[i] == q {
                    i += 1;
                    break;
                }
                i += 1;
            }
            continue;
        }
        if chars[i] == '/' && chars.get(i + 1) == Some(&'*') {
            in_block = true;
            i += 2;
            continue;
        }
        if chars[i] == '/' && chars.get(i + 1) == Some(&'/') {
            return false;
        }
        if is_ident_start(chars[i]) {
            let start = i;
            i += 1;
            while i < chars.len() && is_ident_char(chars[i]) {
                i += 1;
            }
            let name: String = chars[start..i].iter().collect();
            if function_macros.contains_key(&name) {
                let mut j = i;
                while j < chars.len() && chars[j].is_whitespace() {
                    j += 1;
                }
                if chars.get(j) == Some(&'(') {
                    // Scan to matching ')' counting nested parens.
                    let mut depth = 1usize;
                    let mut k = j + 1;
                    while k < chars.len() && depth > 0 {
                        let c = chars[k];
                        if c == '(' {
                            depth += 1;
                        } else if c == ')' {
                            depth -= 1;
                        } else if c == '"' || c == '\'' {
                            let q = c;
                            k += 1;
                            while k < chars.len() {
                                if chars[k] == '\\' && k + 1 < chars.len() {
                                    k += 2;
                                    continue;
                                }
                                if chars[k] == q {
                                    break;
                                }
                                k += 1;
                            }
                        }
                        k += 1;
                    }
                    if depth > 0 {
                        return true;
                    }
                    i = k;
                    continue;
                }
            }
            continue;
        }
        i += 1;
    }
    false
}

fn strip_trailing_comment(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let mut quote: Option<char> = None;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if let Some(q) = quote {
            out.push(c);
            if c == '\\' && i + 1 < chars.len() {
                i += 1;
                out.push(chars[i]);
            } else if c == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        if c == '"' || c == '\'' {
            quote = Some(c);
            out.push(c);
            i += 1;
            continue;
        }
        if c == '/' && chars.get(i + 1) == Some(&'/') {
            // Line comment: drop the rest of the line.
            break;
        }
        if c == '/' && chars.get(i + 1) == Some(&'*') {
            // Block comment: skip it, replace with a space, keep scanning.
            i += 2;
            while i + 1 < chars.len() && !(chars[i] == '*' && chars[i + 1] == '/') {
                i += 1;
            }
            if i + 1 < chars.len() {
                i += 2;
            } else {
                i = chars.len();
            }
            out.push(' ');
            continue;
        }
        out.push(c);
        i += 1;
    }
    out.trim_end().to_string()
}

fn strip_line_comment(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let mut quote: Option<char> = None;
    let mut in_block_comment = false;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if in_block_comment {
            out.push(c);
            if c == '*' && chars.get(i + 1) == Some(&'/') {
                out.push('/');
                in_block_comment = false;
                i += 2;
                continue;
            }
            i += 1;
            continue;
        }
        if let Some(q) = quote {
            out.push(c);
            if c == '\\' && i + 1 < chars.len() {
                i += 1;
                out.push(chars[i]);
            } else if c == q {
                quote = None;
            }
        } else if c == '"' || c == '\'' {
            quote = Some(c);
            out.push(c);
        } else if c == '/' && chars.get(i + 1) == Some(&'*') {
            out.push('/');
            out.push('*');
            in_block_comment = true;
            i += 2;
            continue;
        } else if c == '/' && chars.get(i + 1) == Some(&'/') {
            break;
        } else {
            out.push(c);
        }
        i += 1;
    }
    out.trim_end().to_string()
}

fn parse_macro_definition(rest: &str) -> Option<(String, Option<Vec<String>>, bool, String)> {
    let bytes = rest.as_bytes();
    let mut end = 0;
    while end < bytes.len() && (bytes[end].is_ascii_alphanumeric() || bytes[end] == b'_') {
        end += 1;
    }
    let name = &rest[..end];
    if name.is_empty() || !name.as_bytes()[0].is_ascii_alphabetic() && name.as_bytes()[0] != b'_' {
        return None;
    }
    if bytes.get(end) != Some(&b'(') {
        return Some((
            name.to_string(),
            None,
            false,
            rest[end..].trim().to_string(),
        ));
    }
    let close = rest[end + 1..].find(')')? + end + 1;
    let raw_params = &rest[end + 1..close];
    let mut params = Vec::new();
    let mut variadic = false;
    if !raw_params.trim().is_empty() {
        for (i, p) in raw_params.split(',').enumerate() {
            let p = p.trim();
            if p == "..." {
                if i + 1 != raw_params.split(',').count() {
                    return None;
                }
                variadic = true;
                params.push("__VA_ARGS__".to_string());
            } else if p.chars().next().is_some_and(is_ident_start) && p.chars().all(is_ident_char) {
                params.push(p.to_string());
            } else {
                return None;
            }
        }
    }
    let mut seen = std::collections::HashSet::new();
    for p in &params {
        if !seen.insert(p.as_str()) {
            return None;
        }
    }
    Some((
        name.to_string(),
        Some(params),
        variadic,
        rest[close + 1..].trim().to_string(),
    ))
}

fn expand_function_macros(
    line: &str,
    macros: &HashMap<String, (Vec<String>, bool, String)>,
    depth: usize,
    in_block: &mut bool,
    line_no: usize,
) -> Result<String> {
    if depth > 32 {
        bail!("macro expansion exceeded 32 nested expansions");
    }
    let chars: Vec<char> = line.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        if *in_block {
            out.push(chars[i]);
            if chars[i] == '*' && chars.get(i + 1) == Some(&'/') {
                out.push('/');
                i += 2;
                *in_block = false;
            } else {
                i += 1;
            }
            continue;
        }
        if chars[i] == '"' || chars[i] == '\'' {
            copy_quoted(&chars, &mut i, &mut out);
            continue;
        }
        if chars[i] == '/' && chars.get(i + 1) == Some(&'/') {
            out.extend(&chars[i..]);
            break;
        }
        if chars[i] == '/' && chars.get(i + 1) == Some(&'*') {
            out.push_str("/*");
            i += 2;
            *in_block = true;
            continue;
        }
        if is_ident_start(chars[i]) {
            let start = i;
            i += 1;
            while i < chars.len() && is_ident_char(chars[i]) {
                i += 1;
            }
            let name: String = chars[start..i].iter().collect();
            if let Some((params, variadic, replacement)) = macros.get(&name) {
                let mut open = i;
                while open < chars.len() && chars[open].is_whitespace() {
                    open += 1;
                }
                if chars.get(open) == Some(&'(') {
                    let call_line = line_number_at(&chars, open, line_no);
                    let (mut args, after) = parse_macro_args(&chars, open, call_line)?;
                    if args.is_empty() && !params.is_empty() {
                        args.push(String::new());
                    }
                    let fixed = if *variadic {
                        params.len().saturating_sub(1)
                    } else {
                        params.len()
                    };
                    if args.len() < fixed || (!*variadic && args.len() != params.len()) {
                        bail!(
                            "macro {name} expects {} argument(s), got {}",
                            if *variadic {
                                format!("at least {fixed}")
                            } else {
                                params.len().to_string()
                            },
                            args.len()
                        );
                    }
                    let values: Vec<String> = params
                        .iter()
                        .enumerate()
                        .map(|(idx, _)| {
                            if *variadic && idx + 1 == params.len() {
                                args[idx..].join(", ")
                            } else {
                                args.get(idx).cloned().unwrap_or_default()
                            }
                        })
                        .collect();
                    let expanded = expand_macro_body(replacement, params, &values, &name)?;
                    out.push_str(&expand_function_macros(
                        &expanded,
                        macros,
                        depth + 1,
                        in_block,
                        line_no,
                    )?);
                    i = after;
                    continue;
                }
            }
            out.push_str(&name);
            continue;
        }
        out.push(chars[i]);
        i += 1;
    }
    Ok(out)
}

/// Substitute parameters into a function-like macro body, honouring the
/// C preprocessor operators:
///   `#param`  stringifies the *unexpanded* argument text (whitespace runs
///             collapse to one space; quotes and backslashes are escaped);
///   `a ## b`  pastes two tokens into one (operands may be parameters,
///             whose unexpanded argument text is used, or literal tokens).
/// Plain parameter uses substitute the argument as written; the caller
/// rescans the result, so macro calls inside arguments still expand.
fn expand_macro_body(
    replacement: &str,
    params: &[String],
    values: &[String],
    macro_name: &str,
) -> Result<String> {
    let value_of = |name: &str| -> Option<&str> {
        params
            .iter()
            .position(|p| p == name)
            .map(|idx| values[idx].as_str())
    };
    let chars: Vec<char> = replacement.chars().collect();
    let mut out = String::new();
    let mut i = 0usize;

    // Reads one paste operand at `i` (identifier, number or quoted literal),
    // returning its text with parameters replaced by their raw argument.
    fn read_operand<'a>(
        chars: &[char],
        i: &mut usize,
        value_of: &dyn Fn(&str) -> Option<&'a str>,
    ) -> Option<String> {
        while *i < chars.len() && chars[*i].is_whitespace() {
            *i += 1;
        }
        let c = *chars.get(*i)?;
        if is_ident_start(c) {
            let start = *i;
            while *i < chars.len() && is_ident_char(chars[*i]) {
                *i += 1;
            }
            let word: String = chars[start..*i].iter().collect();
            Some(
                value_of(&word)
                    .map(|v| v.trim().to_string())
                    .unwrap_or(word),
            )
        } else if c.is_ascii_digit() {
            let start = *i;
            while *i < chars.len() && (is_ident_char(chars[*i]) || chars[*i] == '.') {
                *i += 1;
            }
            Some(chars[start..*i].iter().collect())
        } else if c == '"' || c == '\'' {
            let mut text = String::new();
            copy_quoted(chars, i, &mut text);
            Some(text)
        } else {
            None
        }
    }

    // True when chars[i..] starts a `##` paste operator (whitespace allowed
    // between the two `#` tokens, as in C).
    fn at_paste(chars: &[char], mut i: usize) -> bool {
        if chars.get(i) != Some(&'#') {
            return false;
        }
        i += 1;
        while chars.get(i).is_some_and(|c| c.is_whitespace()) {
            i += 1;
        }
        chars.get(i) == Some(&'#')
    }

    while i < chars.len() {
        let c = chars[i];
        if c == '"' || c == '\'' {
            copy_quoted(&chars, &mut i, &mut out);
            continue;
        }
        if c == '/' && chars.get(i + 1) == Some(&'/') {
            out.extend(&chars[i..]);
            break;
        }
        if c == '/' && chars.get(i + 1) == Some(&'*') {
            out.push_str("/*");
            i += 2;
            while i < chars.len() {
                out.push(chars[i]);
                if chars[i] == '*' && chars.get(i + 1) == Some(&'/') {
                    out.push('/');
                    i += 2;
                    break;
                }
                i += 1;
            }
            continue;
        }
        if c == '#' {
            if at_paste(&chars, i) {
                bail!("macro {macro_name}: '##' cannot appear at the start of a replacement list");
            }
            // Stringification: `#param`.
            let mut j = i + 1;
            while chars.get(j).is_some_and(|c| c.is_whitespace()) {
                j += 1;
            }
            let start = j;
            while chars.get(j).is_some_and(|&c| is_ident_char(c)) {
                j += 1;
            }
            let word: String = chars[start..j].iter().collect();
            let Some(raw) = value_of(&word) else {
                bail!(
                    "macro {macro_name}: '#' must be followed by a parameter name, found '{word}'"
                );
            };
            out.push('"');
            let mut pending_space = false;
            for ch in raw.trim().chars() {
                if ch.is_whitespace() {
                    pending_space = true;
                    continue;
                }
                if pending_space {
                    out.push(' ');
                    pending_space = false;
                }
                if ch == '"' || ch == '\\' {
                    out.push('\\');
                }
                out.push(ch);
            }
            out.push('"');
            i = j;
            continue;
        }
        if is_ident_start(c) || c.is_ascii_digit() {
            let Some(mut token) = read_operand(&chars, &mut i, &value_of) else {
                unreachable!("ident/digit starts an operand");
            };
            // Token pasting, possibly chained: a ## b ## c.
            loop {
                let mut j = i;
                while chars.get(j).is_some_and(|c| c.is_whitespace()) {
                    j += 1;
                }
                if !at_paste(&chars, j) {
                    break;
                }
                // Consume `##` (and whitespace around it).
                j += 1;
                while chars.get(j).is_some_and(|c| c.is_whitespace()) {
                    j += 1;
                }
                j += 1; // second '#'
                i = j;
                let Some(rhs) = read_operand(&chars, &mut i, &value_of) else {
                    bail!("macro {macro_name}: '##' must be followed by a token to paste");
                };
                token.push_str(&rhs);
            }
            out.push_str(&token);
            continue;
        }
        out.push(c);
        i += 1;
    }
    Ok(out)
}

fn parse_macro_args(chars: &[char], open: usize, line_no: usize) -> Result<(Vec<String>, usize)> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut depth = 0usize;
    let mut quote: Option<(char, usize)> = None;
    let mut i = open + 1;
    if chars.get(i) == Some(&')') {
        return Ok((Vec::new(), i + 1));
    }
    while i < chars.len() {
        let c = chars[i];
        if let Some((q, _)) = quote {
            current.push(c);
            if c == '\\' && i + 1 < chars.len() {
                i += 1;
                current.push(chars[i]);
            } else if c == q {
                quote = None;
            }
        } else if c == '"' || c == '\'' {
            let quote_line = line_number_at(chars, i, line_no);
            quote = Some((c, quote_line));
            current.push(c);
        } else if c == '/' && chars.get(i + 1) == Some(&'*') {
            let comment_line = line_number_at(chars, i, line_no);
            i += 2;
            while i + 1 < chars.len() && !(chars[i] == '*' && chars[i + 1] == '/') {
                i += 1;
            }
            if i + 1 == chars.len() {
                bail!("line {comment_line}: unterminated block comment in macro arguments");
            }
            i += 2;
            current.push(' ');
            continue;
        } else if c == '/' && chars.get(i + 1) == Some(&'/') {
            // Line comment inside macro argument: skip to end of line.
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            current.push(' ');
            continue;
        } else if c == '(' {
            depth += 1;
            current.push(c);
        } else if c == ')' {
            if depth == 0 {
                args.push(current.trim().to_string());
                return Ok((args, i + 1));
            }
            depth -= 1;
            current.push(c);
        } else if c == ',' && depth == 0 {
            args.push(current.trim().to_string());
            current.clear();
        } else {
            current.push(c);
        }
        i += 1;
    }
    if let Some((quote, quote_line)) = quote {
        let kind = if quote == '"' { "string" } else { "character" };
        bail!("line {quote_line}: unterminated {kind} literal in macro arguments");
    }
    bail!("line {line_no}: unterminated function-like macro invocation")
}

fn copy_quoted(chars: &[char], i: &mut usize, out: &mut String) {
    let quote = chars[*i];
    out.push(quote);
    *i += 1;
    while *i < chars.len() {
        let c = chars[*i];
        out.push(c);
        *i += 1;
        if c == '\\' && *i < chars.len() {
            out.push(chars[*i]);
            *i += 1;
        } else if c == quote {
            break;
        }
    }
}

#[cfg(test)]
fn replace_identifier(source: &str, name: &str, value: &str) -> String {
    let chars: Vec<char> = source.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '"' || chars[i] == '\'' {
            copy_quoted(&chars, &mut i, &mut out);
            continue;
        }
        if chars[i] == '/' && chars.get(i + 1) == Some(&'/') {
            out.extend(&chars[i..]);
            break;
        }
        if chars[i] == '/' && chars.get(i + 1) == Some(&'*') {
            out.push_str("/*");
            i += 2;
            while i < chars.len() {
                out.push(chars[i]);
                if chars[i] == '*' && chars.get(i + 1) == Some(&'/') {
                    out.push('/');
                    i += 2;
                    break;
                }
                i += 1;
            }
            continue;
        }
        if is_ident_start(chars[i]) {
            let start = i;
            i += 1;
            while i < chars.len() && is_ident_char(chars[i]) {
                i += 1;
            }
            let word: String = chars[start..i].iter().collect();
            if word == name {
                out.push_str(value);
            } else {
                out.push_str(&word);
            }
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

fn update_block_state(line: &str, in_block: &mut bool) {
    let chars: Vec<char> = line.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if *in_block {
            if chars[i] == '*' && chars.get(i + 1) == Some(&'/') {
                *in_block = false;
                i += 2;
                continue;
            }
            i += 1;
            continue;
        }
        if chars[i] == '"' || chars[i] == '\'' {
            let quote = chars[i];
            i += 1;
            while i < chars.len() {
                if chars[i] == '\\' && i + 1 < chars.len() {
                    i += 2;
                    continue;
                }
                if chars[i] == quote {
                    i += 1;
                    break;
                }
                i += 1;
            }
            continue;
        }
        if chars[i] == '/' && chars.get(i + 1) == Some(&'*') {
            *in_block = true;
            i += 2;
            continue;
        }
        if chars[i] == '/' && chars.get(i + 1) == Some(&'/') {
            return;
        }
        i += 1;
    }
}

fn substitute_line(line: &str, macros: &HashMap<String, String>, in_block: &mut bool) -> String {
    let chars: Vec<char> = line.chars().collect();
    let mut out = String::with_capacity(line.len());
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if *in_block {
            out.push(c);
            if c == '*' && chars.get(i + 1) == Some(&'/') {
                out.push('/');
                *in_block = false;
                i += 2;
                continue;
            }
            i += 1;
            continue;
        }
        if c == '"' || c == '\'' {
            out.push(c);
            i += 1;
            while i < chars.len() {
                out.push(chars[i]);
                if chars[i] == '\\' && i + 1 < chars.len() {
                    out.push(chars[i + 1]);
                    i += 2;
                    continue;
                }
                if chars[i] == c {
                    i += 1;
                    break;
                }
                i += 1;
            }
            continue;
        }
        if c == '/' && chars.get(i + 1) == Some(&'*') {
            *in_block = true;
            out.push_str("/*");
            i += 2;
            continue;
        }
        if c == '/' && chars.get(i + 1) == Some(&'/') {
            out.extend(&chars[i..]);
            break;
        }
        if is_ident_start(c) {
            let start = i;
            while i < chars.len() && is_ident_char(chars[i]) {
                i += 1;
            }
            let word: String = chars[start..i].iter().collect();
            match macros.get(&word) {
                Some(value) => out.push_str(value),
                None => out.push_str(&word),
            }
            continue;
        }
        out.push(c);
        i += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{preprocess, replace_identifier, source_line_count};

    #[test]
    fn defines_are_substituted_outside_strings_and_comments() {
        let src = "#define N 10\nI64 x = N; // N\nU8 *s = \"N\";\n";
        let out = preprocess(src).unwrap();
        assert!(out.contains("I64 x = 10; // N"), "{out}");
        assert!(out.contains("\"N\""), "{out}");
    }

    #[test]
    fn define_preserves_unicode_and_block_comments_but_strips_trailing_line_comment() {
        let src = "#define S \"سلام // متن\" /* comment */ // trailing\nS\n";
        let out = preprocess(src).unwrap();
        assert!(out.contains("\"سلام // متن\" /* comment */"), "{out}");
        assert!(!out.contains("trailing"), "{out}");
    }

    #[test]
    fn define_line_comment_stripping_respects_block_comments_and_literals() {
        let src = concat!(
            "#define VALUE 10 /* documentation: https://example.com */ + 20\n",
            "#define TEXT \"/* not a comment */ // still text\" \"escaped \\\" quote\\\\\"\n",
            "#define MULTI 1 /* first */ /* second */ + 2 // trailing\n",
            "I32 a = VALUE;\n",
            "U8 *text = TEXT;\n",
            "I32 b = MULTI;\n",
        );
        let out = preprocess(src).unwrap();

        assert!(
            out.contains("I32 a = 10 /* documentation: https://example.com */ + 20;"),
            "{out}"
        );
        assert!(
            out.contains("\"/* not a comment */ // still text\" \"escaped \\\" quote\\\\\""),
            "{out}"
        );
        assert!(
            out.contains("I32 b = 1 /* first */ /* second */ + 2;"),
            "{out}"
        );
        assert!(!out.contains("trailing"), "{out}");
    }

    #[test]
    fn line_comment_stripping_handles_multiline_and_non_nested_block_comments() {
        let input = "10 /* first line\n// still in comment */ + 20 // trailing";
        assert_eq!(
            super::strip_line_comment(input),
            "10 /* first line\n// still in comment */ + 20"
        );

        let nested_looking = "10 /* outer /* not nested // still comment */ + 20 // trailing";
        assert_eq!(
            super::strip_line_comment(nested_looking),
            "10 /* outer /* not nested // still comment */ + 20"
        );
        assert_eq!(super::strip_line_comment(r"'\'' // trailing"), r"'\''");
    }

    #[test]
    fn multiline_source_comments_do_not_start_line_comments() {
        let src = concat!(
            "#define VALUE 10\n",
            "I32 main() {\n",
            "  /* first line\n",
            "     // still a block comment */\n",
            "  return VALUE + 20;\n",
            "}\n",
        );
        let out = preprocess(src).unwrap();
        assert!(out.contains("// still a block comment */"), "{out}");
        assert!(out.contains("return 10 + 20;"), "{out}");
    }

    #[test]
    fn preprocesses_directives_with_carriage_return_line_endings() {
        let src = "#define X 3\rI64 a = X;\rI64 b = X;\r";
        let out = preprocess(src).unwrap();
        assert_eq!(source_line_count(src), 3);
        assert_eq!(out.lines().count(), 3);
        assert!(out.contains("I64 a = 3;"), "{out}");
        assert!(out.contains("I64 b = 3;"), "{out}");
    }

    #[test]
    fn conditionals_select_a_branch_and_keep_line_numbers() {
        let src = "#define A\n#ifdef A\nI64 a;\n#else\nI64 b;\n#endif\nI64 c;\n";
        let out = preprocess(src).unwrap();
        assert_eq!(out.lines().count(), src.lines().count());
        assert!(
            out.contains("I64 a;") && !out.contains("I64 b;") && out.contains("I64 c;"),
            "{out}"
        );
    }

    #[test]
    fn include_becomes_import() {
        assert!(preprocess("#include \"math.HC\"\n")
            .unwrap()
            .contains("import \"math.HC\";"));
    }

    #[test]
    fn function_macros_expand_nested_arguments_and_ignore_literals() {
        let src = "#define ADD(a,b) ((a)+(b))\n#define TWICE(x) ADD(x,x)\nI64 n = TWICE(3);\nU8 *s = \"ADD(1,2)\"; // ADD(4,5)\n";
        let out = preprocess(src).unwrap();
        assert!(out.contains("I64 n = ((3)+(3));"), "{out}");
        assert!(
            out.contains("\"ADD(1,2)\"") && out.contains("// ADD(4,5)"),
            "{out}"
        );
    }

    #[test]
    fn variadic_macros_and_arity_errors_work() {
        let src = "#define CALL(fn,...) fn(__VA_ARGS__)\nCALL(sum,1,2,3);\n#define KEEP(x) \"x\" /* x */ x\nKEEP(7);\n";
        let out = preprocess(src).unwrap();
        assert!(out.contains("sum(1, 2, 3)"), "{out}");
        assert!(out.contains("\"x\" /* x */ 7"), "{out}");
        assert!(preprocess("#define ADD(a,b) a+b\nADD(1);\n").is_err());
    }

    #[test]
    fn function_macros_are_visible_to_ifdef_and_block_comments_are_preserved() {
        let src = "#define F(x) x\n#ifdef F\n/* F(9)\nF(8) */\nI64 x = F(7);\n#endif\n";
        let out = preprocess(src).unwrap();
        assert!(out.contains("/* F(9)\nF(8) */"), "{out}");
        assert!(out.contains("I64 x = 7;"), "{out}");
    }

    #[test]
    fn literals_and_comments_are_scanned_before_macro_identifiers() {
        let src = concat!(
            "#define VALUE 123\n",
            "#define WRAP(x) x\n",
            "#define SUM(a,b) ((a)+(b))\n",
            r#"U8 *url = "https://example.com/VALUE"; U8 *comment = "/* VALUE */"; U8 *slashes = "left // VALUE"; I64 inline = VALUE + SUM(1, VALUE);"#,
            "\n",
            r#"U8 *escaped = "quote: \"VALUE\" slash: \\ VALUE";"#,
            "\n",
            r#"I32 quote = '\''; I32 slash = '/';"#,
            "\n",
            "I64 result = VALUE + SUM(1, VALUE);\n",
            "I64 wrapped = WRAP(VALUE);\n",
            "I64 line = VALUE; // VALUE SUM(1,2)\n",
            "I64 block = VALUE; /* VALUE\n",
            "SUM(1, 2) */\n",
            "I64 after = VALUE;\n",
        );
        let out = preprocess(src).unwrap();

        assert!(
            out.contains(r#"U8 *url = "https://example.com/VALUE";"#),
            "{out}"
        );
        assert!(out.contains(r#"U8 *comment = "/* VALUE */";"#), "{out}");
        assert!(out.contains(r#"U8 *slashes = "left // VALUE";"#), "{out}");
        assert!(out.contains("I64 inline = 123 + ((1)+(123));"), "{out}");
        assert!(
            out.contains(r#"U8 *escaped = "quote: \"VALUE\" slash: \\ VALUE";"#),
            "{out}"
        );
        assert!(
            out.contains(r#"I32 quote = '\''; I32 slash = '/';"#),
            "{out}"
        );
        assert!(out.contains("I64 result = 123 + ((1)+(123));"), "{out}");
        assert!(out.contains("I64 wrapped = 123;"), "{out}");
        assert!(out.contains("I64 line = 123; // VALUE SUM(1,2)"), "{out}");
        assert!(
            out.contains("I64 block = 123; /* VALUE\nSUM(1, 2) */"),
            "{out}"
        );
        assert!(out.contains("I64 after = 123;"), "{out}");
    }

    #[test]
    fn function_macro_arguments_ignore_delimiters_in_comments_and_literals() {
        let src = concat!(
            "#define ID(x) x\n",
            "#define PAIR(a,b) ((a)+(b))\n",
            "I64 nested = PAIR((1+(2)), 3);\n",
            "I64 commented = ID(1 /* , ) ( */ + 2);\n",
            r#"U8 *literal = ID("close ), // /* VALUE */ and quote: \"");"#,
            "\n",
            r#"I32 escaped_char = ID('\'');"#,
            "\n",
        );
        let out = preprocess(src).unwrap();
        assert!(out.contains("I64 nested = (((1+(2)))+(3));"), "{out}");
        assert!(out.contains("I64 commented = 1   + 2;"), "{out}");
        assert!(
            out.contains(r#"U8 *literal = "close ), // /* VALUE */ and quote: \"";"#),
            "{out}"
        );
        assert!(out.contains(r#"I32 escaped_char = '\'';"#), "{out}");
    }

    #[test]
    fn macro_argument_lexical_errors_report_their_source_line() {
        for (source, expected) in [
            (
                "#define ID(x) x\nI64 x = ID(1 /* open\n",
                "line 2: unterminated block comment in macro arguments",
            ),
            (
                "#define ID(x) x\nU8 *s = ID(\"open\n",
                "line 2: unterminated string literal in macro arguments",
            ),
            (
                "#define ID(x) x\nI64 c = ID('\\\n",
                "line 2: unterminated character literal in macro arguments",
            ),
        ] {
            let error = preprocess(source).unwrap_err().to_string();
            assert!(error.contains(expected), "{error}");
        }
    }

    #[test]
    fn parameter_replacement_skips_literals_and_preserves_comments() {
        let source = r#"VALUE "https://example.com/VALUE // VALUE /* VALUE */" "C:\\//folder" "quote: \"VALUE\"" '\'' '/' // VALUE"#;
        assert_eq!(
            replace_identifier(source, "VALUE", "123"),
            r#"123 "https://example.com/VALUE // VALUE /* VALUE */" "C:\\//folder" "quote: \"VALUE\"" '\'' '/' // VALUE"#
        );
        assert_eq!(
            replace_identifier("VALUE /* VALUE */ VALUE", "VALUE", "123"),
            "123 /* VALUE */ 123"
        );
    }

    #[test]
    fn error_directive_fails_only_in_active_branch() {
        assert!(preprocess("#error stop\n").is_err());
        assert!(preprocess("#ifdef MISSING\n#error inactive\n#endif\n").is_ok());
    }

    #[test]
    fn macro_expansion_has_a_recursion_limit() {
        let src = "#define A(x) A(x)\nA(1);\n";
        assert!(preprocess(src).is_err());
    }

    #[test]
    fn malformed_directives_are_rejected() {
        assert!(preprocess("#ifdef A\n").is_err());
        assert!(preprocess("#endif\n").is_err());
        assert!(preprocess("#bogus\n").is_err());
    }
}
