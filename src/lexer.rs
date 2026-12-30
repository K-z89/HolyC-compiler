//! Lexer: turns HolyC source text into a flat token stream.

#[derive(Debug, Clone, PartialEq)]
pub enum Tok {
    // literals
    Int(i64),
    IntMinMagnitude,
    Float(f64),
    Str(String),
    Char(i64),
    Ident(String),

    // keywords
    KwIf,
    KwElse,
    KwWhile,
    KwFor,
    KwDo,
    KwReturn,
    KwBreak,
    KwContinue,
    KwGoto,
    KwClass,
    KwUnion,
    KwSwitch,
    KwCase,
    KwDefault,
    KwTrue,
    KwFalse,
    KwExtern,
    KwPublic,
    KwImport,
    KwTry,
    KwCatch,
    KwThrow,
    KwLock,
    KwAsm,

    // builtin types (HolyC's signature type-naming convention)
    TyU0,
    TyU8,
    TyU16,
    TyU32,
    TyU64,
    TyI0,
    TyI8,
    TyI16,
    TyI32,
    TyI64,
    TyF64,
    TyBool,

    // punctuation / operators
    LParen,
    RParen,
    LBrace,
    RBrace,
    LBracket,
    RBracket,
    Semi,
    Comma,
    Colon,
    Dot,
    Ellipsis,
    Arrow,
    Assign,
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    PlusAssign,
    MinusAssign,
    StarAssign,
    SlashAssign,
    Eq,
    Ne,
    Lt,
    Gt,
    Le,
    Ge,
    AndAnd,
    OrOr,
    Not,
    Amp,
    Pipe,
    Caret,
    Tilde,
    Shl,
    Shr,
    Inc,
    Dec,
    Question,
    Backtick,
    PercentAssign,
    AmpAssign,
    PipeAssign,
    CaretAssign,
    ShlAssign,
    ShrAssign,

    Eof,
}

pub struct Lexer<'a> {
    src: &'a [u8],
    pos: usize,
    pub line: usize,
}

impl<'a> Lexer<'a> {
    pub fn new(src: &'a str) -> Self {
        Lexer {
            src: src.as_bytes(),
            pos: 0,
            line: 1,
        }
    }

    fn peek(&self) -> u8 {
        *self.src.get(self.pos).unwrap_or(&0)
    }
    fn peek2(&self) -> u8 {
        *self.src.get(self.pos + 1).unwrap_or(&0)
    }
    fn bump(&mut self) -> u8 {
        let c = self.peek();
        self.pos += 1;
        let previous_is_cr = self.pos >= 2 && self.src[self.pos - 2] == b'\r';
        if c == b'\r' || (c == b'\n' && !previous_is_cr) {
            self.line += 1;
        }
        c
    }

    fn skip_ws_and_comments(&mut self) -> anyhow::Result<()> {
        loop {
            match self.peek() {
                b' ' | b'\t' | b'\r' | b'\n' => {
                    self.bump();
                }
                b'/' if self.peek2() == b'/' => {
                    while !matches!(self.peek(), b'\n' | b'\r' | 0) {
                        self.bump();
                    }
                }
                b'/' if self.peek2() == b'*' => {
                    let start_line = self.line;
                    self.bump();
                    self.bump();
                    while !(self.peek() == b'*' && self.peek2() == b'/') && self.peek() != 0 {
                        self.bump();
                    }
                    if self.peek() == 0 {
                        anyhow::bail!("line {start_line}: unterminated block comment");
                    }
                    self.bump();
                    self.bump();
                }
                _ => break,
            }
        }
        Ok(())
    }

    pub fn tokenize(mut self) -> anyhow::Result<Vec<(Tok, usize)>> {
        let mut out = Vec::new();
        loop {
            self.skip_ws_and_comments()?;
            let line = self.line;
            let c = self.peek();
            if c == 0 {
                // Distinguish a real end-of-input from a NUL byte embedded in
                // the source text. The former is a normal EOF token; the latter
                // means the input is corrupt and we must not silently ignore
                // everything after it.
                if self.pos < self.src.len() {
                    anyhow::bail!("line {line}: unexpected NUL byte in source");
                }
                out.push((Tok::Eof, line));
                break;
            }
            let tok = if c.is_ascii_digit() {
                self.lex_number()?
            } else if c == b'"' {
                self.lex_string()?
            } else if c == b'\'' {
                self.lex_char()?
            } else if c.is_ascii_alphabetic() || c == b'_' {
                self.lex_ident()
            } else {
                self.lex_punct()?
            };
            out.push((tok, line));
        }
        Ok(out)
    }

    fn lex_number(&mut self) -> anyhow::Result<Tok> {
        let start = self.pos;
        // Explicit radix prefixes are accepted as portable extensions. `_` is
        // a visual separator and is ignored only inside numeric literals.
        if self.peek() == b'0' && matches!(self.peek2(), b'x' | b'X' | b'b' | b'B' | b'o' | b'O') {
            let prefix = self.peek2().to_ascii_lowercase();
            self.bump();
            self.bump();
            let digits_start = self.pos;
            while self.peek().is_ascii_hexdigit() || self.peek() == b'_' {
                self.bump();
            }
            let raw = std::str::from_utf8(&self.src[digits_start..self.pos])?;
            let digits: String = raw.chars().filter(|c| *c != '_').collect();
            if digits.is_empty() {
                anyhow::bail!("line {}: expected digits after radix prefix", self.line);
            }
            let radix = match prefix {
                b'x' => 16,
                b'b' => 2,
                b'o' => 8,
                _ => unreachable!(),
            };
            if digits.is_empty() || !digits.chars().all(|c| c.is_digit(radix)) {
                anyhow::bail!("line {}: invalid base-{radix} integer literal", self.line);
            }
            let value = u64::from_str_radix(&digits, radix).map_err(|_| {
                anyhow::anyhow!("line {}: integer literal is out of range", self.line)
            })?;
            return Ok(Tok::Int(value as i64));
        }

        let mut is_float = false;
        while self.peek().is_ascii_digit() || self.peek() == b'_' {
            self.bump();
        }
        if self.peek() == b'.' && self.peek2().is_ascii_digit() {
            is_float = true;
            self.bump();
            while self.peek().is_ascii_digit() || self.peek() == b'_' {
                self.bump();
            }
        }
        if matches!(self.peek(), b'e' | b'E') {
            let signed = matches!(self.peek2(), b'+' | b'-');
            let first_digit = self.src.get(self.pos + if signed { 2 } else { 1 });
            if first_digit.is_some_and(|d| d.is_ascii_digit()) {
                is_float = true;
                self.bump();
                if signed {
                    self.bump();
                }
                while self.peek().is_ascii_digit() || self.peek() == b'_' {
                    self.bump();
                }
            }
        }
        let raw = std::str::from_utf8(&self.src[start..self.pos])?;
        let normalized: String = raw.chars().filter(|c| *c != '_').collect();
        if is_float {
            Ok(Tok::Float(normalized.parse().map_err(|_| {
                anyhow::anyhow!("line {}: float literal is out of range", self.line)
            })?))
        } else {
            if normalized == "9223372036854775808" {
                Ok(Tok::IntMinMagnitude)
            } else {
                Ok(Tok::Int(normalized.parse().map_err(|_| {
                    anyhow::anyhow!("line {}: integer literal is out of range", self.line)
                })?))
            }
        }
    }

    fn lex_string(&mut self) -> anyhow::Result<Tok> {
        let start_line = self.line;
        self.bump(); // opening quote
        let mut s: Vec<u8> = Vec::new();
        while self.peek() != b'"' && self.peek() != 0 {
            let c = self.bump();
            if c == b'\\' {
                if self.peek() == 0 {
                    anyhow::bail!("line {start_line}: unterminated escape in string literal");
                }
                let esc = self.bump();
                s.push(match esc {
                    b'n' => b'\n',
                    b't' => b'\t',
                    b'r' => b'\r',
                    b'0' => 0,
                    b'\\' => b'\\',
                    b'"' => b'"',
                    b'\'' => b'\'',
                    other => anyhow::bail!(
                        "line {}: unknown escape sequence \\{}",
                        self.line,
                        other as char
                    ),
                });
            } else {
                // Copy raw bytes so multi-byte UTF-8 text (e.g. Persian) survives intact.
                s.push(c);
            }
        }
        if self.peek() == 0 {
            anyhow::bail!("line {start_line}: unterminated string literal");
        }
        self.bump(); // closing quote
        Ok(Tok::Str(String::from_utf8_lossy(&s).into_owned()))
    }

    fn lex_char(&mut self) -> anyhow::Result<Tok> {
        let start_line = self.line;
        self.bump();
        let mut chars = Vec::new();
        loop {
            match self.peek() {
                b'\'' => {
                    if chars.is_empty() {
                        anyhow::bail!("line {start_line}: empty character literal");
                    }
                    self.bump();
                    break;
                }
                0 | b'\n' | b'\r' => {
                    anyhow::bail!("line {start_line}: unterminated character literal")
                }
                _ if chars.len() == 8 => {
                    anyhow::bail!(
                        "line {start_line}: character literal exceeds HolyC's 8-character limit"
                    )
                }
                b'\\' => {
                    self.bump();
                    chars.push(self.lex_char_escape(start_line)?);
                }
                _ => chars.push(self.lex_char_value()?),
            }
        }

        // Keep the frontend's pre-existing code-point value for a single
        // character. HolyC packs multi-character constants into eight bytes.
        if chars.len() == 1 {
            return Ok(Tok::Char(chars[0] as i64));
        }
        let packed = chars.iter().enumerate().fold(0u64, |value, (index, ch)| {
            value | (u64::from(*ch as u8) << (index * 8))
        });
        Ok(Tok::Char(packed as i64))
    }

    fn lex_char_value(&mut self) -> anyhow::Result<u32> {
        if self.peek().is_ascii() {
            return Ok(u32::from(self.bump()));
        }
        let rest = std::str::from_utf8(&self.src[self.pos..])?;
        let ch = rest
            .chars()
            .next()
            .ok_or_else(|| anyhow::anyhow!("unterminated character literal"))?;
        self.pos += ch.len_utf8();
        Ok(ch as u32)
    }

    fn lex_char_escape(&mut self, start_line: usize) -> anyhow::Result<u32> {
        if matches!(self.peek(), 0 | b'\n' | b'\r') {
            anyhow::bail!("line {start_line}: unterminated character escape");
        }
        let esc = self.bump();
        Ok(match esc {
            b'n' => u32::from(b'\n'),
            b't' => u32::from(b'\t'),
            b'r' => u32::from(b'\r'),
            b'0' => 0,
            b'\\' => u32::from(b'\\'),
            b'\'' => u32::from(b'\''),
            b'"' => u32::from(b'"'),
            b'`' => u32::from(b'`'),
            b'd' => u32::from(b'$'),
            b'x' | b'X' => {
                let mut value = 0u32;
                let mut digits = 0;
                while digits < 2 && self.peek().is_ascii_hexdigit() {
                    let digit = self.bump() as char;
                    value = (value << 4) | digit.to_digit(16).unwrap();
                    digits += 1;
                }
                if digits == 0 {
                    anyhow::bail!("line {start_line}: expected hexadecimal digits after \\x");
                }
                value
            }
            other => {
                let escaped = if other.is_ascii() {
                    (other as char).to_string()
                } else {
                    self.pos -= 1;
                    char::from_u32(self.lex_char_value()?)
                        .map_or_else(|| "?".to_string(), |ch| ch.to_string())
                };
                anyhow::bail!("line {start_line}: unknown character escape \\{escaped}");
            }
        })
    }

    fn lex_ident(&mut self) -> Tok {
        let start = self.pos;
        while self.peek().is_ascii_alphanumeric() || self.peek() == b'_' {
            self.bump();
        }
        let s = std::str::from_utf8(&self.src[start..self.pos])
            .unwrap()
            .to_string();
        match s.as_str() {
            "if" => Tok::KwIf,
            "else" => Tok::KwElse,
            "while" => Tok::KwWhile,
            "for" => Tok::KwFor,
            "do" => Tok::KwDo,
            "return" => Tok::KwReturn,
            "break" => Tok::KwBreak,
            "continue" => Tok::KwContinue,
            "goto" => Tok::KwGoto,
            "class" => Tok::KwClass,
            "union" => Tok::KwUnion,
            "switch" => Tok::KwSwitch,
            "case" => Tok::KwCase,
            "default" => Tok::KwDefault,
            "TRUE" => Tok::KwTrue,
            "FALSE" => Tok::KwFalse,
            "extern" => Tok::KwExtern,
            "public" => Tok::KwPublic,
            "import" => Tok::KwImport,
            "try" => Tok::KwTry,
            "catch" => Tok::KwCatch,
            "throw" => Tok::KwThrow,
            "lock" => Tok::KwLock,
            "asm" => Tok::KwAsm,
            "U0" => Tok::TyU0,
            "U8" => Tok::TyU8,
            "U16" => Tok::TyU16,
            "U32" => Tok::TyU32,
            "U64" => Tok::TyU64,
            "I0" => Tok::TyI0,
            "I8" => Tok::TyI8,
            "I16" => Tok::TyI16,
            "I32" => Tok::TyI32,
            "I64" => Tok::TyI64,
            "F64" => Tok::TyF64,
            "Bool" => Tok::TyBool,
            _ => Tok::Ident(s),
        }
    }

    fn lex_punct(&mut self) -> anyhow::Result<Tok> {
        let c = self.bump();
        let n = self.peek();
        Ok(match (c, n) {
            (b'.', b'.') if self.peek2() == b'.' => {
                self.bump();
                self.bump();
                Tok::Ellipsis
            }
            (b'+', b'+') => {
                self.bump();
                Tok::Inc
            }
            (b'-', b'-') => {
                self.bump();
                Tok::Dec
            }
            (b'-', b'>') => {
                self.bump();
                Tok::Arrow
            }
            (b'+', b'=') => {
                self.bump();
                Tok::PlusAssign
            }
            (b'-', b'=') => {
                self.bump();
                Tok::MinusAssign
            }
            (b'*', b'=') => {
                self.bump();
                Tok::StarAssign
            }
            (b'/', b'=') => {
                self.bump();
                Tok::SlashAssign
            }
            (b'=', b'=') => {
                self.bump();
                Tok::Eq
            }
            (b'!', b'=') => {
                self.bump();
                Tok::Ne
            }
            (b'<', b'=') => {
                self.bump();
                Tok::Le
            }
            (b'>', b'=') => {
                self.bump();
                Tok::Ge
            }
            (b'<', b'<') => {
                self.bump();
                if self.peek() == b'=' {
                    self.bump();
                    Tok::ShlAssign
                } else {
                    Tok::Shl
                }
            }
            (b'>', b'>') => {
                self.bump();
                if self.peek() == b'=' {
                    self.bump();
                    Tok::ShrAssign
                } else {
                    Tok::Shr
                }
            }
            (b'%', b'=') => {
                self.bump();
                Tok::PercentAssign
            }
            (b'&', b'=') => {
                self.bump();
                Tok::AmpAssign
            }
            (b'|', b'=') => {
                self.bump();
                Tok::PipeAssign
            }
            (b'^', b'=') => {
                self.bump();
                Tok::CaretAssign
            }
            (b'`', _) => Tok::Backtick,
            (b'&', b'&') => {
                self.bump();
                Tok::AndAnd
            }
            (b'|', b'|') => {
                self.bump();
                Tok::OrOr
            }
            (b'(', _) => Tok::LParen,
            (b')', _) => Tok::RParen,
            (b'{', _) => Tok::LBrace,
            (b'}', _) => Tok::RBrace,
            (b'[', _) => Tok::LBracket,
            (b']', _) => Tok::RBracket,
            (b';', _) => Tok::Semi,
            (b',', _) => Tok::Comma,
            (b':', _) => Tok::Colon,
            (b'.', _) => Tok::Dot,
            (b'=', _) => Tok::Assign,
            (b'+', _) => Tok::Plus,
            (b'-', _) => Tok::Minus,
            (b'*', _) => Tok::Star,
            (b'/', _) => Tok::Slash,
            (b'%', _) => Tok::Percent,
            (b'<', _) => Tok::Lt,
            (b'>', _) => Tok::Gt,
            (b'!', _) => Tok::Not,
            (b'&', _) => Tok::Amp,
            (b'|', _) => Tok::Pipe,
            (b'^', _) => Tok::Caret,
            (b'~', _) => Tok::Tilde,
            (b'?', _) => Tok::Question,
            _ => anyhow::bail!(
                "unexpected character '{}' (0x{:02x}) on line {}",
                c as char,
                c,
                self.line
            ),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{Lexer, Tok};

    #[test]
    fn tokenizes_basic_literals_and_escapes() {
        let tokens = Lexer::new(r#"42 3.5 "a\n" '\t'"#).tokenize().unwrap();
        assert_eq!(tokens[0].0, Tok::Int(42));
        assert_eq!(tokens[1].0, Tok::Float(3.5));
        assert_eq!(tokens[2].0, Tok::Str("a\n".to_string()));
        assert_eq!(tokens[3].0, Tok::Char(0x09));
    }

    #[test]
    fn rejects_unterminated_block_comment() {
        assert!(Lexer::new("/* never closed").tokenize().is_err());
    }

    #[test]
    fn rejects_unterminated_string() {
        assert!(Lexer::new("\"never closed").tokenize().is_err());
    }

    #[test]
    fn packs_multi_character_constants_in_little_endian_order() {
        let tokens = Lexer::new("'A' 'ABC' 'ABCD' 'HELLO' 'ABCDEFGH'")
            .tokenize()
            .unwrap();
        assert_eq!(tokens[0].0, Tok::Char(0x41));
        assert_eq!(tokens[1].0, Tok::Char(0x434241));
        assert_eq!(tokens[2].0, Tok::Char(0x44434241));
        assert_eq!(tokens[3].0, Tok::Char(0x4f4c4c4548));
        assert_eq!(tokens[4].0, Tok::Char(0x4847464544434241));
    }

    #[test]
    fn character_literal_diagnostics_distinguish_empty_and_unterminated() {
        assert!(Lexer::new("''")
            .tokenize()
            .unwrap_err()
            .to_string()
            .contains("empty character literal"));
        assert!(Lexer::new("'A")
            .tokenize()
            .unwrap_err()
            .to_string()
            .contains("unterminated character literal"));
        assert!(Lexer::new("'\\")
            .tokenize()
            .unwrap_err()
            .to_string()
            .contains("unterminated character escape"));
        assert!(Lexer::new("'ABCDEFGHI'")
            .tokenize()
            .unwrap_err()
            .to_string()
            .contains("8-character limit"));
    }

    #[test]
    fn tokenizes_basic_and_escaped_character_literals() {
        let tokens = Lexer::new(r#"'A' '\'' '\\' '\n'"#).tokenize().unwrap();
        assert_eq!(tokens[0].0, Tok::Char(0x41));
        assert_eq!(tokens[1].0, Tok::Char(0x27));
        assert_eq!(tokens[2].0, Tok::Char(0x5c));
        assert_eq!(tokens[3].0, Tok::Char(0x0a));
    }

    #[test]
    fn escaped_characters_are_packed_as_single_bytes() {
        let tokens = Lexer::new(r"'\nA' 'A\x42'").tokenize().unwrap();
        assert_eq!(tokens[0].0, Tok::Char(0x410a));
        assert_eq!(tokens[1].0, Tok::Char(0x4241));
    }

    #[test]
    fn supports_holyc_hex_and_extended_character_escapes() {
        let tokens = Lexer::new(r"'\x41' '\XFF' '\`' '\d'").tokenize().unwrap();
        assert_eq!(tokens[0].0, Tok::Char(0x41));
        assert_eq!(tokens[1].0, Tok::Char(0xff));
        assert_eq!(tokens[2].0, Tok::Char(0x60));
        assert_eq!(tokens[3].0, Tok::Char(0x24));
    }

    #[test]
    fn rejects_invalid_escapes_and_invalid_hex_escape() {
        for source in [r"'\q'", r"'\x'", r"'\xG'"] {
            assert!(
                Lexer::new(source).tokenize().is_err(),
                "unexpectedly accepted {source}"
            );
        }
    }

    #[test]
    fn retains_unicode_single_character_values_and_packs_latin1_bytes() {
        let tokens = Lexer::new("'é' 'éA'").tokenize().unwrap();
        assert_eq!(tokens[0].0, Tok::Char(0xe9));
        assert_eq!(tokens[1].0, Tok::Char(0x41e9));
    }

    #[test]
    fn eighth_character_uses_the_signed_i64_bit_pattern_without_overflow() {
        let tokens = Lexer::new(r"'\x41BCDEFG' '\x41BCDE\xFFG'")
            .tokenize()
            .unwrap();
        assert_eq!(tokens[0].0, Tok::Char(0x47464544434241));
        assert_eq!(tokens[1].0, Tok::Char(0x47ff4544434241));

        let high_bit = Lexer::new(r"'ABCDEFG\xFF'").tokenize().unwrap();
        assert_eq!(high_bit[0].0, Tok::Char(0xff47464544434241u64 as i64));
    }

    #[test]
    fn tokenizes_exponent_floats() {
        let tokens = Lexer::new("1e3 2.5E-1").tokenize().unwrap();
        assert_eq!(tokens[0].0, Tok::Float(1000.0));
        assert_eq!(tokens[1].0, Tok::Float(0.25));
    }

    #[test]
    fn tokenizes_binary_octal_and_digit_separators() {
        let tokens = Lexer::new("0b1010 0o17 0xFF_FF 1_000 1_2.5_0")
            .tokenize()
            .unwrap();
        assert_eq!(tokens[0].0, Tok::Int(10));
        assert_eq!(tokens[1].0, Tok::Int(15));
        assert_eq!(tokens[2].0, Tok::Int(65535));
        assert_eq!(tokens[3].0, Tok::Int(1000));
        assert_eq!(tokens[4].0, Tok::Float(12.5));
    }

    #[test]
    fn tokenizes_minimum_integer_magnitude_and_unicode_characters() {
        let tokens = Lexer::new("9223372036854775808 'é'").tokenize().unwrap();
        assert_eq!(tokens[0].0, Tok::IntMinMagnitude);
        assert_eq!(tokens[1].0, Tok::Char(0xe9));
    }

    #[test]
    fn rejects_integer_magnitudes_larger_than_i64_min() {
        assert!(Lexer::new("9223372036854775809").tokenize().is_err());
    }

    #[test]
    fn rejects_invalid_binary_digits() {
        assert!(Lexer::new("0b102").tokenize().is_err());
    }

    #[test]
    fn keeps_utf8_text_in_strings_intact() {
        let tokens = Lexer::new("\"سلام\"").tokenize().unwrap();
        assert_eq!(tokens[0].0, Tok::Str("سلام".to_string()));
    }

    #[test]
    fn tracks_all_supported_newline_sequences() {
        let tokens = Lexer::new("I64 a;\rI64 b;\r\nI64 c;").tokenize().unwrap();
        let identifiers: Vec<_> = tokens
            .iter()
            .filter_map(|(tok, line)| match tok {
                Tok::Ident(name) => Some((name.as_str(), *line)),
                _ => None,
            })
            .collect();
        assert_eq!(identifiers, [("a", 1), ("b", 2), ("c", 3)]);
    }

    #[test]
    fn line_comments_stop_at_carriage_return() {
        let tokens = Lexer::new("// comment\rI64 value;").tokenize().unwrap();
        assert_eq!(tokens[0].0, Tok::TyI64);
        assert_eq!(tokens[0].1, 2);
    }
}
