//! Deterministic JSON parsing and serialization with key-order preservation.
//!
//! Mirrors the Node.js core's `jsonio.js`: precise parse errors with JSON
//! paths, duplicate-key detection, insertion-order preservation, and
//! short/unicode escape handling on output.

use std::fmt::Write as _;
use std::ops::{Deref, DerefMut};

/// Insertion-ordered JSON object.
#[derive(Debug, Clone, PartialEq)]
pub struct Obj(pub Vec<(String, Json)>);

impl Obj {
    pub fn new() -> Self {
        Obj(Vec::new())
    }

    /// Alias for `get`, mirroring `Json::obj_get`.
    pub fn obj_get(&self, key: &str) -> Option<&Json> {
        self.get(key)
    }

    /// Alias for `get_mut`, mirroring `Json::obj_get_mut`.
    pub fn obj_get_mut(&mut self, key: &str) -> Option<&mut Json> {
        self.get_mut(key)
    }

    pub fn get(&self, key: &str) -> Option<&Json> {
        self.0.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }

    pub fn get_mut(&mut self, key: &str) -> Option<&mut Json> {
        self.0.iter_mut().find(|(k, _)| k == key).map(|(_, v)| v)
    }

    pub fn has(&self, key: &str) -> bool {
        self.0.iter().any(|(k, _)| k == key)
    }

    pub fn insert(&mut self, key: String, value: Json) {
        if let Some(slot) = self.0.iter_mut().find(|(k, _)| *k == key) {
            slot.1 = value;
        } else {
            self.0.push((key, value));
        }
    }

    pub fn remove(&mut self, key: &str) -> bool {
        let before = self.0.len();
        self.0.retain(|(k, _)| k != key);
        self.0.len() != before
    }

    #[allow(dead_code)]
    pub fn keys(&self) -> Vec<&str> {
        self.0.iter().map(|(k, _)| k.as_str()).collect()
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl Default for Obj {
    fn default() -> Self {
        Obj::new()
    }
}

impl Deref for Obj {
    type Target = Vec<(String, Json)>;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for Obj {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<Json>),
    /// Insertion-ordered object.
    Obj(Obj),
}

#[derive(Debug)]
pub struct JsonError {
    pub code: &'static str,
    pub message: String,
    pub path: String,
}

impl std::fmt::Display for JsonError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} (at path {})", self.message, self.path)
    }
}

impl std::error::Error for JsonError {}

impl Json {
    pub fn obj_get(&self, key: &str) -> Option<&Json> {
        match self {
            Json::Obj(pairs) => pairs.get(key),
            _ => None,
        }
    }

    #[allow(dead_code)]
    pub fn obj_get_mut(&mut self, key: &str) -> Option<&mut Json> {
        match self {
            Json::Obj(pairs) => pairs.get_mut(key),
            _ => None,
        }
    }

    #[allow(dead_code)]
    pub fn obj_has(&self, key: &str) -> bool {
        matches!(self, Json::Obj(pairs) if pairs.has(key))
    }

    pub fn as_obj(&self) -> Option<&Obj> {
        match self {
            Json::Obj(pairs) => Some(pairs),
            _ => None,
        }
    }

    pub fn as_arr(&self) -> Option<&Vec<Json>> {
        match self {
            Json::Arr(items) => Some(items),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Json::Str(s) => Some(s),
            _ => None,
        }
    }

    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Json::Num(n) => Some(*n),
            _ => None,
        }
    }

    #[allow(dead_code)]
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Json::Bool(b) => Some(*b),
            _ => None,
        }
    }

    pub fn is_null(&self) -> bool {
        matches!(self, Json::Null)
    }

    pub fn new_obj() -> Json {
        Json::Obj(Obj::new())
    }

    #[allow(dead_code)]
    pub fn new() -> Json {
        Json::Obj(Obj::new())
    }

    pub fn insert(&mut self, key: String, value: Json) {
        if let Json::Obj(pairs) = self {
            pairs.insert(key, value);
        }
    }

    pub fn remove(&mut self, key: &str) -> bool {
        if let Json::Obj(pairs) = self {
            pairs.remove(key)
        } else {
            false
        }
    }

    #[allow(dead_code)]
    pub fn keys(&self) -> Vec<&str> {
        match self {
            Json::Obj(pairs) => pairs.keys(),
            _ => Vec::new(),
        }
    }
}

pub fn parse(text: &str, source: &str) -> Result<Json, JsonError> {
    let mut p = Parser {
        chars: text.chars().collect(),
        pos: 0,
        line: 1,
        line_start: 0,
        path: Vec::new(),
        source: source.to_string(),
    };
    p.skip_ws();
    let value = p.parse_value("$")?;
    p.skip_ws();
    if p.pos < p.chars.len() {
        return Err(p.err("PARSE_ERROR", "trailing content"));
    }
    Ok(value)
}

struct Parser {
    chars: Vec<char>,
    pos: usize,
    line: usize,
    line_start: usize,
    path: Vec<String>,
    source: String,
}

impl Parser {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn err(&self, code: &'static str, message: &str) -> JsonError {
        JsonError {
            code,
            message: format!(
                "{}: {} (at line {}, column {})",
                self.source,
                message,
                self.line,
                self.pos - self.line_start + 1
            ),
            path: if self.path.is_empty() {
                "$".to_string()
            } else {
                format!("$.{}", self.path.join("."))
            },
        }
    }

    fn advance(&mut self) -> char {
        let ch = self.peek().unwrap_or('\0');
        self.pos += 1;
        if ch == '\n' {
            self.line += 1;
            self.line_start = self.pos;
        }
        ch
    }

    fn skip_ws(&mut self) {
        while let Some(ch) = self.peek() {
            if ch == ' ' || ch == '\t' || ch == '\n' || ch == '\r' {
                self.advance();
            } else {
                break;
            }
        }
    }

    fn parse_value(&mut self, value_path: &str) -> Result<Json, JsonError> {
        self.skip_ws();
        match self.peek() {
            None => Err(self.err("PARSE_ERROR", "unexpected end of input, expected a JSON value")),
            Some('{') => self.parse_object(value_path),
            Some('[') => self.parse_array(value_path),
            Some('\"') => Ok(Json::Str(self.parse_string()?)),
            Some('t') | Some('f') => self.parse_bool(),
            Some('n') => self.parse_null(),
            Some('-') => self.parse_number(),
            Some(c) if c.is_ascii_digit() => self.parse_number(),
            Some(c) => Err(self.err("PARSE_ERROR", &format!("unexpected character {:?}", c))),
        }
    }

    fn starts_with_str(&self, s: &str) -> bool {
        let chars: Vec<char> = s.chars().collect();
        let end = self.pos + chars.len();
        if end > self.chars.len() {
            return false;
        }
        self.chars[self.pos..end] == chars[..]
    }

    fn parse_bool(&mut self) -> Result<Json, JsonError> {
        if self.starts_with_str("true") {
            for _ in 0..4 {
                self.advance();
            }
            Ok(Json::Bool(true))
        } else if self.starts_with_str("false") {
            for _ in 0..5 {
                self.advance();
            }
            Ok(Json::Bool(false))
        } else {
            Err(self.err("PARSE_ERROR", "invalid boolean literal"))
        }
    }

    fn parse_null(&mut self) -> Result<Json, JsonError> {
        if self.starts_with_str("null") {
            for _ in 0..4 {
                self.advance();
            }
            Ok(Json::Null)
        } else {
            Err(self.err("PARSE_ERROR", "invalid null literal"))
        }
    }

    fn parse_string(&mut self) -> Result<String, JsonError> {
        self.advance(); // opening quote
        let mut out = String::new();
        loop {
            match self.peek() {
                None => return Err(self.err("PARSE_ERROR", "unterminated string")),
                Some('\"') => {
                    self.advance();
                    return Ok(out);
                }
                Some('\\') => {
                    self.advance();
                    match self.advance() {
                        '\"' => out.push('\"'),
                        '\\' => out.push('\\'),
                        '/' => out.push('/'),
                        'b' => out.push('\u{0008}'),
                        'f' => out.push('\u{000C}'),
                        'n' => out.push('\n'),
                        'r' => out.push('\r'),
                        't' => out.push('\t'),
                        'u' => {
                            let mut hex = String::new();
                            for _ in 0..4 {
                                let h = self.advance();
                                if !h.is_ascii_hexdigit() {
                                    return Err(self.err("PARSE_ERROR", "invalid \\u escape"));
                                }
                                hex.push(h);
                            }
                            let code = u32::from_str_radix(&hex, 16)
                                .map_err(|_| self.err("PARSE_ERROR", "invalid \\u escape"))?;
                            out.push(char::from_u32(code)
                                .ok_or_else(|| self.err("PARSE_ERROR", "invalid \\u escape"))?);
                        }
                        c => return Err(self.err("PARSE_ERROR", &format!("invalid escape \\{}", c))),
                    }
                }
                Some(c) if (c as u32) < 0x20 => {
                    return Err(self.err("PARSE_ERROR", "unescaped control character in string"))
                }
                Some(c) => {
                    out.push(c);
                    self.advance();
                }
            }
        }
    }

    fn parse_number(&mut self) -> Result<Json, JsonError> {
        let start = self.pos;
        if self.peek() == Some('-') {
            self.advance();
        }
        match self.peek() {
            Some(c) if c.is_ascii_digit() => {
                if self.peek() == Some('0') {
                    self.advance();
                } else {
                    while matches!(self.peek(), Some(c) if c.is_ascii_digit()) {
                        self.advance();
                    }
                }
            }
            _ => return Err(self.err("PARSE_ERROR", "invalid number")),
        }
        if self.peek() == Some('.') {
            self.advance();
            if !matches!(self.peek(), Some(c) if c.is_ascii_digit()) {
                return Err(self.err("PARSE_ERROR", "expected digit after decimal point"));
            }
            while matches!(self.peek(), Some(c) if c.is_ascii_digit()) {
                self.advance();
            }
        }
        if matches!(self.peek(), Some('e') | Some('E')) {
            self.advance();
            if matches!(self.peek(), Some('+') | Some('-')) {
                self.advance();
            }
            if !matches!(self.peek(), Some(c) if c.is_ascii_digit()) {
                return Err(self.err("PARSE_ERROR", "invalid exponent in number"));
            }
            while matches!(self.peek(), Some(c) if c.is_ascii_digit()) {
                self.advance();
            }
        }
        let raw: String = self.chars[start..self.pos].iter().collect();
        let num: f64 = raw
            .parse()
            .map_err(|_| self.err("PARSE_ERROR", &format!("invalid number {}", raw)))?;
        if !num.is_finite() {
            return Err(self.err("PARSE_ERROR", &format!("invalid number {}", raw)));
        }
        Ok(Json::Num(num))
    }

    fn parse_array(&mut self, value_path: &str) -> Result<Json, JsonError> {
        self.advance(); // '['
        let mut items = Vec::new();
        self.skip_ws();
        if self.peek() == Some(']') {
            self.advance();
            return Ok(Json::Arr(items));
        }
        loop {
            let path = format!("{}[{}]", value_path, items.len());
            items.push(self.parse_value(&path)?);
            self.skip_ws();
            match self.peek() {
                Some(',') => {
                    self.advance();
                }
                Some(']') => {
                    self.advance();
                    return Ok(Json::Arr(items));
                }
                Some(c) => {
                    return Err(self.err(
                        "PARSE_ERROR",
                        &format!("expected ',' or ']' but found {:?}", c),
                    ))
                }
                None => return Err(self.err("PARSE_ERROR", "unexpected end of array")),
            }
        }
    }

    fn parse_object(&mut self, value_path: &str) -> Result<Json, JsonError> {
        self.advance(); // '{'
        let mut pairs = Obj::new();
        self.skip_ws();
        if self.peek() == Some('}') {
            self.advance();
            return Ok(Json::Obj(pairs));
        }
        loop {
            self.skip_ws();
            if self.peek() != Some('\"') {
                return Err(self.err("PARSE_ERROR", "expected object key string"));
            }
            let key = self.parse_string()?;
            self.skip_ws();
            if self.peek() != Some(':') {
                return Err(self.err("PARSE_ERROR", &format!("expected ':' after key {:?}", key)));
            }
            self.advance();
            if pairs.has(&key) {
                return Err(self.err("DUPLICATE_KEY", &format!("duplicate object key {:?}", key)));
            }
            self.path.push(key.clone());
            let value = self.parse_value(&format!("{}.{}", value_path, key))?;
            self.path.pop();
            pairs.insert(key, value);
            self.skip_ws();
            match self.peek() {
                Some(',') => {
                    self.advance();
                }
                Some('}') => {
                    self.advance();
                    return Ok(Json::Obj(pairs));
                }
                Some(c) => {
                    return Err(self.err(
                        "PARSE_ERROR",
                        &format!("expected ',' or '}}' but found {:?}", c),
                    ))
                }
                None => return Err(self.err("PARSE_ERROR", "unexpected end of object")),
            }
        }
    }
}

fn format_number(n: f64) -> String {
    if n == 0.0 && n.is_sign_negative() {
        return "-0".to_string();
    }
    let s = format!("{}", n);
    s
}

fn encode_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('\"');
    for ch in s.chars() {
        match ch {
            '\"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{0008}' => out.push_str("\\b"),
            '\u{000C}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('\"');
    out
}

pub fn stringify(value: &Json, indent: usize) -> String {
    let mut out = String::new();
    write_value(&mut out, value, indent, 0);
    if indent != 0 {
        out.push('\n');
    }
    out
}

fn write_value(out: &mut String, value: &Json, indent: usize, level: usize) {
    match value {
        Json::Null => out.push_str("null"),
        Json::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Json::Num(n) => {
            if !n.is_finite() {
                out.push_str("null"); // defensive; parser rejects non-finite
            } else {
                out.push_str(&format_number(*n));
            }
        }
        Json::Str(s) => out.push_str(&encode_string(s)),
        Json::Arr(items) => {
            if items.is_empty() {
                out.push_str("[]");
                return;
            }
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                if indent != 0 {
                    let _ = write!(out, "\n{}", " ".repeat(indent * (level + 1)));
                }
                write_value(out, item, indent, level + 1);
            }
            if indent != 0 {
                let _ = write!(out, "\n{}", " ".repeat(indent * level));
            }
            out.push(']');
        }
        Json::Obj(pairs) => {
            if pairs.is_empty() {
                out.push_str("{}");
                return;
            }
            out.push('{');
            for (i, (key, value)) in pairs.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                if indent != 0 {
                    let _ = write!(out, "\n{}", " ".repeat(indent * (level + 1)));
                }
                out.push_str(&encode_string(key));
                out.push(':');
                if indent != 0 {
                    out.push(' ');
                }
                write_value(out, value, indent, level + 1);
            }
            if indent != 0 {
                let _ = write!(out, "\n{}", " ".repeat(indent * level));
            }
            out.push('}');
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_stringifies_a_simple_document() {
        let v = parse("{\"a\": 1, \"b\": [true, null]}", "test");
        assert!(v.is_ok());
        let v = v.unwrap();
        let s = stringify(&v, 2);
        assert!(s.contains("\"a\""));
        let v2 = parse(&s, "round");
        assert!(v2.is_ok());
        assert_eq!(v, v2.unwrap());
    }

    #[test]
    fn preserves_key_insertion_order() {
        let v = parse("{\"z\": 1, \"a\": 2, \"m\": 3}", "test").unwrap();
        if let Json::Obj(o) = &v {
            assert_eq!(o.keys(), vec!["z", "a", "m"]);
        } else {
            panic!("expected object");
        }
    }

    #[test]
    fn rejects_duplicate_keys() {
        let err = parse("{\"a\": 1, \"a\": 2}", "test");
        assert!(err.is_err());
        assert_eq!(err.unwrap_err().code, "DUPLICATE_KEY");
    }

    #[test]
    fn reports_parse_errors_with_paths() {
        let err = parse("{\"a\": }", "test");
        assert!(err.is_err());
        assert!(err.unwrap_err().message.contains('a'));
    }

    #[test]
    fn rejects_trailing_content() {
        let err = parse("{\"a\": 1} junk", "test");
        assert!(err.is_err());
    }

    #[test]
    fn handles_escapes_and_control_characters() {
        let v = parse("{\"s\": \"a\\\"b\\\\c\"}", "test").unwrap();
        assert_eq!(v.obj_get("s").unwrap().as_str(), Some("a\"b\\c"));
    }

    #[test]
    fn rejects_unescaped_control_characters() {
        let err = parse("{\"s\": \"a\nb\"}", "test");
        assert!(err.is_err());
    }

    #[test]
    fn formats_numbers_deterministically() {
        let v = parse("[1, 1.5, 0.1, 100]", "test").unwrap();
        let s = stringify(&v, 0);
        assert_eq!(s, "[1,1.5,0.1,100]");
    }
}
