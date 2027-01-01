// Molang syntax validation.
//
// Conservative, side-effect-free checking: we tokenize and parse the Molang
// subset used by particle components (arithmetic, comparisons, logical ops,
// ternary expressions, function calls, dotted variable access, assignment
// statements separated by ';') and report unknown variables/functions as
// warnings. Molang is NEVER executed.

export const KNOWN_MOLANG_FUNCTIONS = [
  'math.abs',
  'math.ceil',
  'math.clamp',
  'math.cos',
  'math.exp',
  'math.floor',
  'math.log',
  'math.max',
  'math.min',
  'math.pow',
  'math.random',
  'math.random_integer',
  'math.round',
  'math.sin',
  'math.sqrt',
  'math.tan',
];

const KNOWN_VARIABLE_ROOTS = ['this', 'q', 'variable'];

export class MolangError extends Error {
  constructor(code, message) {
    super(message);
    this.name = 'MolangError';
    this.code = code;
  }
}

const TOKEN_TYPES = {
  NUMBER: 'NUMBER',
  STRING: 'STRING',
  IDENT: 'IDENT',
  OP: 'OP',
  PUNCT: 'PUNCT',
  END: 'END',
};

const TWO_CHAR_OPS = new Set(['==', '!=', '<=', '>=', '&&', '||']);
const ONE_CHAR_OPS = new Set(['+', '-', '*', '/', '%', '<', '>', '=', '!', '?', ':']);

function tokenize(text, errors) {
  const tokens = [];
  let pos = 0;
  const line = () => text.slice(0, pos).split('\n').length;

  const isDigit = (ch) => ch >= '0' && ch <= '9';
  const isIdentStart = (ch) => /[A-Za-z_]/.test(ch);
  const isIdentPart = (ch) => /[A-Za-z0-9_]/.test(ch);

  while (pos < text.length) {
    const ch = text[pos];
    if (/\s/.test(ch)) {
      pos += 1;
      continue;
    }
    const at = line();
    if (ch === '"' || ch === "'") {
      const quote = ch;
      pos += 1;
      let str = '';
      while (pos < text.length && text[pos] !== quote) {
        if (text[pos] === '\\' && pos + 1 < text.length) {
          str += text[pos + 1];
          pos += 2;
        } else {
          str += text[pos];
          pos += 1;
        }
      }
      if (pos >= text.length) {
        errors.push({ code: 'MOLANG_SYNTAX_ERROR', message: `unterminated string starting at line ${at}`, at });
        pos = text.length;
      } else {
        pos += 1;
      }
      tokens.push({ type: TOKEN_TYPES.STRING, value: str, at });
      continue;
    }
    if (ch === '.' && isDigit(text[pos + 1])) {
      const start = pos;
      pos += 1;
      while (pos < text.length && isDigit(text[pos])) pos += 1;
      tokens.push({ type: TOKEN_TYPES.NUMBER, value: text.slice(start, pos), at });
      continue;
    }
    if (ch === 'q' && text[pos + 1] === '.' && isDigit(text[pos + 2])) {
      // Molang fixed-point literal, e.g. q.0
      const start = pos;
      pos += 2;
      while (pos < text.length && isDigit(text[pos])) pos += 1;
      tokens.push({ type: TOKEN_TYPES.NUMBER, value: text.slice(start, pos), at });
      continue;
    }
    if (isDigit(ch) || ch === '-') {
      // '-' is an operator unless it starts a number
      const start = pos;
      if (ch === '-' && text[pos + 1] === '(') {
        pos += 1;
        tokens.push({ type: TOKEN_TYPES.OP, value: '-', at });
        continue;
      }
      if (ch === '-' && !isDigit(text[pos + 1])) {
        pos += 1;
        tokens.push({ type: TOKEN_TYPES.OP, value: '-', at });
        continue;
      }
      pos += 1;
      while (pos < text.length && isDigit(text[pos])) pos += 1;
      if (text[pos] === '.' && isDigit(text[pos + 1])) {
        pos += 1;
        while (pos < text.length && isDigit(text[pos])) pos += 1;
      }
      if (text[pos] === 'e' || text[pos] === 'E') {
        pos += 1;
        if (text[pos] === '+' || text[pos] === '-') pos += 1;
        if (isDigit(text[pos])) {
          while (pos < text.length && isDigit(text[pos])) pos += 1;
        }
      }
      tokens.push({ type: TOKEN_TYPES.NUMBER, value: text.slice(start, pos), at });
      continue;
    }
    if (isIdentStart(ch)) {
      const start = pos;
      pos += 1;
      while (pos < text.length && isIdentPart(text[pos])) pos += 1;
      tokens.push({ type: TOKEN_TYPES.IDENT, value: text.slice(start, pos), at });
      continue;
    }
    const two = text.slice(pos, pos + 2);
    if (TWO_CHAR_OPS.has(two)) {
      pos += 2;
      tokens.push({ type: TOKEN_TYPES.OP, value: two, at });
      continue;
    }
    if (ONE_CHAR_OPS.has(ch)) {
      pos += 1;
      tokens.push({ type: TOKEN_TYPES.OP, value: ch, at });
      continue;
    }
    if ('()[]{};,.'.includes(ch)) {
      pos += 1;
      tokens.push({ type: TOKEN_TYPES.PUNCT, value: ch, at });
      continue;
    }
    errors.push({ code: 'MOLANG_SYNTAX_ERROR', message: `unexpected character ${JSON.stringify(ch)} at line ${at}`, at });
    pos += 1;
  }
  tokens.push({ type: TOKEN_TYPES.END, value: '', at: line() });
  return tokens;
}

function isNumberOrExpression(token) {
  return token.type === TOKEN_TYPES.NUMBER || token.type === TOKEN_TYPES.STRING;
}

class Parser {
  constructor(tokens, errors, warnings) {
    this.tokens = tokens;
    this.pos = 0;
    this.errors = errors;
    this.warnings = warnings;
  }

  peek() {
    return this.tokens[this.pos];
  }

  next() {
    return this.tokens[this.pos++];
  }

  expectPunct(value) {
    const t = this.peek();
    if (t.type !== TOKEN_TYPES.PUNCT || t.value !== value) {
      this.errors.push({ code: 'MOLANG_SYNTAX_ERROR', message: `expected '${value}' but found ${JSON.stringify(t.value || '<end>')} at line ${t.at}`, at: t.at });
      return false;
    }
    this.pos += 1;
    return true;
  }

  isOp(value) {
    const t = this.peek();
    return t.type === TOKEN_TYPES.OP && t.value === value;
  }

  isPunct(value) {
    const t = this.peek();
    return t.type === TOKEN_TYPES.PUNCT && t.value === value;
  }

  parseStatements() {
    if (this.peek().type === TOKEN_TYPES.END) return;
    while (!this.isPunct(';') && this.peek().type !== TOKEN_TYPES.END) {
      const start = this.pos;
      this.parseStatement();
      if (this.pos === start) {
        // no progress (syntax error on current token): consume it to guarantee termination
        if (this.peek().type !== TOKEN_TYPES.END) this.pos += 1;
      } else if (!this.isPunct(';') && this.peek().type !== TOKEN_TYPES.END) {
        this.errors.push({ code: 'MOLANG_SYNTAX_ERROR', message: `expected ';' or end of input but found ${JSON.stringify(this.peek().value)} at line ${this.peek().at}`, at: this.peek().at });
      }
      if (this.isPunct(';')) this.next();
    }
    if (this.peek().type !== TOKEN_TYPES.END) {
      this.errors.push({ code: 'MOLANG_SYNTAX_ERROR', message: `expected end of input but found ${JSON.stringify(this.peek().value)} at line ${this.peek().at}`, at: this.peek().at });
    }
  }

  parseStatement() {
    // expression statement, optionally an assignment: <expr> '=' <expr>
    this.parseExpression(0);
    if (this.isOp('=')) {
      this.next();
      this.parseExpression(0);
    }
  }

  // precedence-climbing expression parser
  parseExpression(minPrec) {
    let left = this.parseUnary();
    while (true) {
      const t = this.peek();
      let prec = -1;
      if (t.type === TOKEN_TYPES.OP) {
        if (t.value === '||') prec = 1;
        else if (t.value === '&&') prec = 2;
        else if (t.value === '<' || t.value === '>' || t.value === '<=' || t.value === '>=') prec = 3;
        else if (t.value === '==' || t.value === '!=') prec = 4;
        else if (t.value === '+' || t.value === '-') prec = 5;
        else if (t.value === '*' || t.value === '/' || t.value === '%') prec = 6;
      }
      if (t.type === TOKEN_TYPES.OP && t.value === '?') prec = 0;
      if (prec < 0 || prec < minPrec) break;
      this.next();
      const right = this.parseExpression(prec + 1);
      left = { kind: 'binop', op: t.value, at: t.at };
      if (t.value === '?') {
        if (this.isOp(':')) this.next(); // ':' tokenizes as an operator
        this.parseExpression(0); // discard third branch, keep validating it
      }
      void right;
    }
    return left;
  }

  parseUnary() {
    const t = this.peek();
    if (t.type === TOKEN_TYPES.OP && (t.value === '-' || t.value === '!' || t.value === '+')) {
      this.next();
      this.parseUnary();
      return { kind: 'unary' };
    }
    return this.parsePostfix();
  }

  parsePostfix() {
    let node = this.parsePrimary();
    while (true) {
      const t = this.peek();
      if (t.type === TOKEN_TYPES.PUNCT && (t.value === '.' || t.value === '[')) {
        this.next();
        if (t.value === '.') {
          const member = this.next();
          if (member.type !== TOKEN_TYPES.IDENT) {
            this.errors.push({ code: 'MOLANG_SYNTAX_ERROR', message: `expected member name after '.' at line ${member.at}`, at: member.at });
          }
        } else {
          this.parseExpression(7);
          this.expectPunct(']');
        }
      } else if (t.type === TOKEN_TYPES.PUNCT && t.value === '(') {
        // function call
        this.next();
        if (this.peek().type !== TOKEN_TYPES.PUNCT || this.peek().value !== ')') {
          this.parseExpression(0);
          while (this.isPunct(',')) {
            this.next();
            this.parseExpression(0);
          }
        }
        this.expectPunct(')');
      } else {
        break;
      }
    }
    return node;
  }

  parsePrimary() {
    const t = this.peek();
    if (t.type === TOKEN_TYPES.NUMBER || t.type === TOKEN_TYPES.STRING) {
      this.next();
      return { kind: 'literal' };
    }
    if (t.type === TOKEN_TYPES.PUNCT && t.value === '(') {
      this.next();
      this.parseExpression(0);
      this.expectPunct(')');
      return { kind: 'group' };
    }
    if (t.type === TOKEN_TYPES.IDENT) {
      this.next();
      const pathParts = [t.value];
      while (this.isPunct('.')) {
        this.next();
        const member = this.next();
        if (member.type !== TOKEN_TYPES.IDENT) {
          this.errors.push({ code: 'MOLANG_SYNTAX_ERROR', message: `expected identifier after '.' at line ${member.at}`, at: member.at });
          return { kind: 'ident' };
        }
        pathParts.push(member.value);
      }
      const path = pathParts.join('.');
      if (pathParts.length === 1) {
        if (!KNOWN_VARIABLE_ROOTS.includes(path)) {
          this.warnings.push({ code: 'MOLANG_UNKNOWN_VARIABLE', message: `unknown variable '${path}' at line ${t.at}`, at: t.at });
        }
      } else if (pathParts[0].toLowerCase() === 'math') {
        const lower = path.toLowerCase();
        if (!KNOWN_MOLANG_FUNCTIONS.some((f) => f.toLowerCase() === lower)) {
          this.warnings.push({ code: 'MOLANG_UNKNOWN_FUNCTION', message: `unknown math function '${path}' at line ${t.at}`, at: t.at });
        }
      } else if (!KNOWN_VARIABLE_ROOTS.includes(pathParts[0])) {
        this.warnings.push({ code: 'MOLANG_UNKNOWN_VARIABLE', message: `unknown variable root '${pathParts[0]}' in '${path}' at line ${t.at}`, at: t.at });
      }
      return { kind: 'ident', path };
    }
    this.errors.push({ code: 'MOLANG_SYNTAX_ERROR', message: `unexpected ${JSON.stringify(t.value || '<end>')} at line ${t.at}`, at: t.at });
    return { kind: 'error' };
  }
}

/**
 * Validate a Molang expression (or statement block).
 * Returns { ok, errors: [], warnings: [] }. Never executes the expression.
 */
export function validateMolang(text) {
  if (typeof text !== 'string') {
    return { ok: false, errors: [{ code: 'MOLANG_INVALID_INPUT', message: 'expression must be a string' }], warnings: [] };
  }
  if (text.trim().length === 0) {
    return { ok: false, errors: [{ code: 'MOLANG_EMPTY', message: 'expression is empty' }], warnings: [] };
  }
  const errors = [];
  const warnings = [];
  const tokens = tokenize(text, errors);
  const parser = new Parser(tokens, errors, warnings);
  parser.parseStatements();
  return { ok: errors.length === 0, errors, warnings };
}
