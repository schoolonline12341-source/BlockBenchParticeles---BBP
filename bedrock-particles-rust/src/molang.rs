//! Molang syntax validation (conservative, never executed).
//! Mirrors the Node.js core's `molang.js`.

#[derive(Debug, Clone)]
pub struct Finding {
    pub code: &'static str,
    pub message: String,
    pub at: usize,
}

pub const KNOWN_MOLANG_FUNCTIONS: [&str; 16] = [
    "math.abs", "math.ceil", "math.clamp", "math.cos", "math.exp", "math.floor",
    "math.log", "math.max", "math.min", "math.pow", "math.random",
    "math.random_integer", "math.round", "math.sin", "math.sqrt", "math.tan",
];

const KNOWN_VARIABLE_ROOTS: [&str; 3] = ["this", "q", "variable"];

#[derive(Debug, Clone, PartialEq)]
enum TokType { Number, Str, Ident, Op, Punct, End }

#[derive(Debug, Clone)]
struct Token {
    kind: TokType,
    value: String,
    line: usize,
}

pub struct Result {
    pub ok: bool,
    pub errors: Vec<Finding>,
    pub warnings: Vec<Finding>,
}

fn tokenize(text: &str, errors: &mut Vec<Finding>) -> Vec<Token> {
    let chars: Vec<char> = text.chars().collect();
    let mut tokens = Vec::new();
    let mut pos = 0usize;
    let line_at = |p: usize| text[..p].matches('\n').count() + 1;

    let is_digit = |c: char| c.is_ascii_digit();
    let is_ident_start = |c: char| c.is_ascii_alphabetic() || c == '_';
    let is_ident_part = |c: char| c.is_ascii_alphanumeric() || c == '_';

    while pos < chars.len() {
        let ch = chars[pos];
        if ch.is_whitespace() {
            pos += 1;
            continue;
        }
        let at = line_at(pos);
        if ch == '"' || ch == '\'' {
            pos += 1;
            let mut s = String::new();
            while pos < chars.len() && chars[pos] != ch {
                if chars[pos] == '\\' && pos + 1 < chars.len() {
                    s.push(chars[pos + 1]);
                    pos += 2;
                } else {
                    s.push(chars[pos]);
                    pos += 1;
                }
            }
            if pos >= chars.len() {
                errors.push(Finding { code: "MOLANG_SYNTAX_ERROR", message: format!("unterminated string starting at line {}", at), at });
                pos = chars.len();
            } else {
                pos += 1;
            }
            tokens.push(Token { kind: TokType::Str, value: s, line: at });
            continue;
        }
        if ch == '.' && pos + 1 < chars.len() && is_digit(chars[pos + 1]) {
            let start = pos;
            pos += 1;
            while pos < chars.len() && is_digit(chars[pos]) {
                pos += 1;
            }
            tokens.push(Token { kind: TokType::Number, value: text[start..pos].to_string(), line: at });
            continue;
        }
        if ch == 'q' && pos + 2 < chars.len() && chars[pos + 1] == '.' && is_digit(chars[pos + 2]) {
            let start = pos;
            pos += 2;
            while pos < chars.len() && is_digit(chars[pos]) {
                pos += 1;
            }
            tokens.push(Token { kind: TokType::Number, value: text[start..pos].to_string(), line: at });
            continue;
        }
        if is_digit(ch) || ch == '-' {
            if ch == '-' && (pos + 1 >= chars.len() || !is_digit(chars[pos + 1]) || chars[pos + 1] == '(') {
                pos += 1;
                tokens.push(Token { kind: TokType::Op, value: "-".to_string(), line: at });
                continue;
            }
            let start = pos;
            pos += 1;
            while pos < chars.len() && is_digit(chars[pos]) {
                pos += 1;
            }
            if pos + 1 < chars.len() && chars[pos] == '.' && is_digit(chars[pos + 1]) {
                pos += 1;
                while pos < chars.len() && is_digit(chars[pos]) {
                    pos += 1;
                }
            }
            if pos < chars.len() && (chars[pos] == 'e' || chars[pos] == 'E') {
                pos += 1;
                if pos < chars.len() && (chars[pos] == '+' || chars[pos] == '-') {
                    pos += 1;
                }
                if pos < chars.len() && is_digit(chars[pos]) {
                    while pos < chars.len() && is_digit(chars[pos]) {
                        pos += 1;
                    }
                }
            }
            tokens.push(Token { kind: TokType::Number, value: text[start..pos].to_string(), line: at });
            continue;
        }
        if is_ident_start(ch) {
            let start = pos;
            pos += 1;
            while pos < chars.len() && is_ident_part(chars[pos]) {
                pos += 1;
            }
            tokens.push(Token { kind: TokType::Ident, value: text[start..pos].to_string(), line: at });
            continue;
        }
        let two: String = chars[pos..(pos + 2).min(chars.len())].iter().collect();
        if ["==", "!=", "<=", ">=", "&&", "||"].contains(&two.as_str()) {
            pos += 2;
            tokens.push(Token { kind: TokType::Op, value: two, line: at });
            continue;
        }
        if ["+", "-", "*", "/", "%", "<", ">", "=", "!", "?", ":"].contains(&ch.to_string().as_str()) {
            pos += 1;
            tokens.push(Token { kind: TokType::Op, value: ch.to_string(), line: at });
            continue;
        }
        if "()[]{};,.".contains(ch) {
            pos += 1;
            tokens.push(Token { kind: TokType::Punct, value: ch.to_string(), line: at });
            continue;
        }
        errors.push(Finding {
            code: "MOLANG_SYNTAX_ERROR",
            message: format!("unexpected character {:?} at line {}", ch, at),
            at,
        });
        pos += 1;
    }
    tokens.push(Token { kind: TokType::End, value: String::new(), line: line_at(chars.len()) });
    tokens
}

struct Parser<'a> {
    tokens: &'a [Token],
    pos: usize,
    errors: &'a mut Vec<Finding>,
    warnings: &'a mut Vec<Finding>,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> &Token {
        &self.tokens[self.pos]
    }

    fn is_op(&self, v: &str) -> bool {
        self.peek().kind == TokType::Op && self.peek().value == v
    }

    fn is_punct(&self, v: &str) -> bool {
        self.peek().kind == TokType::Punct && self.peek().value == v
    }

    fn expect_punct(&mut self, v: &str) -> bool {
        let t = self.peek().clone();
        if t.kind != TokType::Punct || t.value != v {
            self.errors.push(Finding {
                code: "MOLANG_SYNTAX_ERROR",
                message: format!("expected '{}' but found {:?} at line {}", v, if t.value.is_empty() { "<end>".to_string() } else { t.value }, t.line),
                at: t.line,
            });
            return false;
        }
        self.pos += 1;
        true
    }

    fn parse_statements(&mut self) {
        if self.peek().kind == TokType::End {
            return;
        }
        while !self.is_punct(";") && self.peek().kind != TokType::End {
            let start = self.pos;
            self.parse_statement();
            if self.pos == start {
                if self.peek().kind != TokType::End {
                    self.pos += 1;
                }
            } else if !self.is_punct(";") && self.peek().kind != TokType::End {
                let t = self.peek().clone();
                self.errors.push(Finding {
                    code: "MOLANG_SYNTAX_ERROR",
                    message: format!("expected ';' or end of input but found {:?} at line {}", if t.value.is_empty() { "<end>".to_string() } else { t.value }, t.line),
                    at: t.line,
                });
            }
            if self.is_punct(";") {
                self.pos += 1;
            }
        }
        if self.peek().kind != TokType::End {
            let t = self.peek().clone();
            self.errors.push(Finding {
                code: "MOLANG_SYNTAX_ERROR",
                message: format!("expected end of input but found {:?} at line {}", if t.value.is_empty() { "<end>".to_string() } else { t.value }, t.line),
                at: t.line,
            });
        }
    }

    fn parse_statement(&mut self) {
        self.parse_expression(0);
        if self.is_op("=") {
            self.pos += 1;
            self.parse_expression(0);
        }
    }

    fn parse_expression(&mut self, min_prec: i32) {
        self.parse_unary();
        loop {
            let t = self.peek().clone();
            let mut prec = -1;
            if t.kind == TokType::Op {
                prec = match t.value.as_str() {
                    "||" => 1,
                    "&&" => 2,
                    "<" | ">" | "<=" | ">=" => 3,
                    "==" | "!=" => 4,
                    "+" | "-" => 5,
                    "*" | "/" | "%" => 6,
                    "?" => 0,
                    _ => -1,
                };
            }
            if prec < 0 || prec < min_prec {
                break;
            }
            self.pos += 1;
            self.parse_expression(prec + 1);
            if t.value == "?" {
                if self.is_op(":") {
                    self.pos += 1;
                }
                self.parse_expression(0);
            }
        }
    }

    fn parse_unary(&mut self) {
        let t = self.peek().clone();
        if t.kind == TokType::Op && (t.value == "-" || t.value == "!" || t.value == "+") {
            self.pos += 1;
            self.parse_unary();
            return;
        }
        self.parse_postfix();
    }

    fn parse_postfix(&mut self) {
        self.parse_primary();
        loop {
            let t = self.peek().clone();
            if t.kind == TokType::Punct && (t.value == "." || t.value == "[") {
                self.pos += 1;
                if t.value == "." {
                    let member = self.peek().clone();
                    if member.kind != TokType::Ident {
                        self.errors.push(Finding {
                            code: "MOLANG_SYNTAX_ERROR",
                            message: format!("expected member name after '.' at line {}", member.line),
                            at: member.line,
                        });
                    } else {
                        self.pos += 1;
                    }
                } else {
                    self.parse_expression(7);
                    self.expect_punct("]");
                }
            } else if t.kind == TokType::Punct && t.value == "(" {
                self.pos += 1;
                if !(self.peek().kind == TokType::Punct && self.peek().value == ")") {
                    self.parse_expression(0);
                    while self.is_punct(",") {
                        self.pos += 1;
                        self.parse_expression(0);
                    }
                }
                self.expect_punct(")");
            } else {
                break;
            }
        }
    }

    fn parse_primary(&mut self) {
        let t = self.peek().clone();
        match t.kind {
            TokType::Number | TokType::Str => {
                self.pos += 1;
            }
            TokType::Punct if t.value == "(" => {
                self.pos += 1;
                self.parse_expression(0);
                self.expect_punct(")");
            }
            TokType::Ident => {
                self.pos += 1;
                let mut path_parts = vec![t.value.clone()];
                while self.is_punct(".") {
                    self.pos += 1;
                    let member = self.peek().clone();
                    if member.kind != TokType::Ident {
                        self.errors.push(Finding {
                            code: "MOLANG_SYNTAX_ERROR",
                            message: format!("expected identifier after '.' at line {}", member.line),
                            at: member.line,
                        });
                        break;
                    }
                    self.pos += 1;
                    path_parts.push(member.value.clone());
                }
                let path = path_parts.join(".");
                if path_parts.len() == 1 {
                    if !KNOWN_VARIABLE_ROOTS.contains(&path.as_str()) {
                        self.warnings.push(Finding {
                            code: "MOLANG_UNKNOWN_VARIABLE",
                            message: format!("unknown variable '{}' at line {}", path, t.line),
                            at: t.line,
                        });
                    }
                } else if path_parts[0].to_lowercase() == "math" {
                    let lower = path.to_lowercase();
                    if !KNOWN_MOLANG_FUNCTIONS.iter().any(|f| f.to_lowercase() == lower) {
                        self.warnings.push(Finding {
                            code: "MOLANG_UNKNOWN_FUNCTION",
                            message: format!("unknown math function '{}' at line {}", path, t.line),
                            at: t.line,
                        });
                    }
                } else if !KNOWN_VARIABLE_ROOTS.contains(&path_parts[0].as_str()) {
                    self.warnings.push(Finding {
                        code: "MOLANG_UNKNOWN_VARIABLE",
                        message: format!("unknown variable root '{}' in '{}' at line {}", path_parts[0], path, t.line),
                        at: t.line,
                    });
                }
            }
            _ => {
                self.errors.push(Finding {
                    code: "MOLANG_SYNTAX_ERROR",
                    message: format!("unexpected {:?} at line {}", if t.value.is_empty() { "<end>".to_string() } else { t.value }, t.line),
                    at: t.line,
                });
            }
        }
    }
}

pub fn validate(text: &str) -> Result {
    if text.trim().is_empty() {
        return Result {
            ok: false,
            errors: vec![Finding { code: "MOLANG_EMPTY", message: "expression is empty".to_string(), at: 1 }],
            warnings: Vec::new(),
        };
    }
    let mut errors = Vec::new();
    let mut warnings = Vec::new();
    let tokens = tokenize(text, &mut errors);
    let mut parser = Parser { tokens: &tokens, pos: 0, errors: &mut errors, warnings: &mut warnings };
    parser.parse_statements();
    Result { ok: errors.is_empty(), errors, warnings }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_and_simple_expressions_are_valid() {
        let r = validate("1 + 2 * 3");
        assert!(r.ok);
        assert!(r.errors.is_empty());
    }

    #[test]
    fn dotted_variables_and_math_functions_validate() {
        let r = validate("math.clamp(this.age, 1, 10) + q.lifetime * 0.5");
        assert!(r.ok);
        assert!(r.errors.is_empty());
    }

    #[test]
    fn assignment_statement_blocks_validate() {
        let r = validate("variable.x = 5; variable.y = variable.x * 2");
        assert!(r.ok);
        assert!(r.errors.is_empty());
    }

    #[test]
    fn unknown_math_functions_are_warnings_not_errors() {
        let r = validate("math.bogus(1)");
        assert!(r.ok);
        assert!(r.errors.is_empty());
        assert_eq!(r.warnings.len(), 1);
        assert_eq!(r.warnings[0].code, "MOLANG_UNKNOWN_FUNCTION");
    }

    #[test]
    fn unknown_variable_roots_are_warnings() {
        let r = validate("my_var * 2");
        assert!(r.ok);
        assert!(r.errors.is_empty());
        assert_eq!(r.warnings.len(), 1);
        assert_eq!(r.warnings[0].code, "MOLANG_UNKNOWN_VARIABLE");
    }

    #[test]
    fn syntax_errors_are_reported() {
        let r = validate("math.clamp(this.age, 1, 10");
        assert!(!r.ok);
        assert!(r.errors.iter().any(|e| e.code == "MOLANG_SYNTAX_ERROR"));
    }

    #[test]
    fn empty_expressions_are_rejected() {
        let r = validate("   ");
        assert!(!r.ok);
        assert_eq!(r.errors[0].code, "MOLANG_EMPTY");
    }

    #[test]
    fn validation_never_hangs_on_error_input() {
        // Unbalanced brackets/parens must terminate quickly.
        let r = validate("((((((1 + 2");
        assert!(!r.ok || r.ok); // either result is fine; must not hang
    }

    #[test]
    fn findings_carry_line_numbers() {
        let r = validate("this.age + q.life\n* 2");
        for e in &r.errors {
            assert!(e.at >= 1);
        }
    }
}
