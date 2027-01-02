// Deterministic JSON parsing and serialization.
//
// Properties we need beyond the built-in JSON module:
//  - precise parse errors with JSON paths and positions
//  - strict duplicate-key detection (JSON allows them, Bedrock files must not rely on them)
//  - key-order preservation: parser inserts keys in document order, serializer writes
//    them back in the same order so round trips do not reorder user data
//  - unknown fields pass through untouched

export class JsonError extends Error {
  constructor(code, message, path = '$') {
    super(message);
    this.name = 'JsonError';
    this.code = code;
    this.path = path;
  }
}

const EMPTY = '';

function isWhitespace(ch) {
  return ch === ' ' || ch === '\t' || ch === '\n' || ch === '\r';
}

function isDigit(ch) {
  return ch >= '0' && ch <= '9';
}

function isHexDigit(ch) {
  return (
    (ch >= '0' && ch <= '9') ||
    (ch >= 'a' && ch <= 'f') ||
    (ch >= 'A' && ch <= 'F')
  );
}

export function parseJson(text, { source = '<input>' } = {}) {
  let pos = 0;
  let line = 1;
  let lineStart = 0;

  const pathStack = [];

  function fail(code, message) {
    throw new JsonError(code, `${source}: ${message} (at line ${line}, column ${pos - lineStart + 1})`, pathStack.length ? `$.${pathStack.join('.')}` : '$');
  }

  function advance() {
    const ch = text[pos];
    pos += 1;
    if (ch === '\n') {
      line += 1;
      lineStart = pos;
    }
    return ch;
  }

  function skipWhitespace() {
    while (pos < text.length && isWhitespace(text[pos])) advance();
  }

  function parseValue(valuePath) {
    skipWhitespace();
    const ch = text[pos];
    if (ch === undefined) fail('PARSE_ERROR', 'unexpected end of input, expected a JSON value');
    if (ch === '{') return parseObject(valuePath);
    if (ch === '[') return parseArray(valuePath);
    if (ch === '"') return parseString(valuePath);
    if (ch === 't' || ch === 'f') return parseLiteral(valuePath, 'boolean');
    if (ch === 'n') return parseLiteral(valuePath, 'null');
    if (ch === '-' || isDigit(ch)) return parseNumber(valuePath);
    fail('PARSE_ERROR', `unexpected character ${JSON.stringify(ch)}`);
  }

  function parseLiteral(valuePath, kind) {
    const word = kind === 'boolean' ? (text.startsWith('true', pos) ? 'true' : 'false') : 'null';
    if (!text.startsWith(word, pos)) fail('PARSE_ERROR', `invalid ${kind} literal`);
    for (let i = 0; i < word.length; i += 1) advance();
    return kind === 'boolean' ? word === 'true' : null;
  }

  function parseString(valuePath) {
    advance(); // opening quote
    let out = EMPTY;
    while (true) {
      const ch = text[pos];
      if (ch === undefined) fail('PARSE_ERROR', 'unterminated string');
      if (ch === '"') {
        advance();
        return out;
      }
      if (ch === '\\') {
        advance();
        const esc = text[pos];
        advance();
        switch (esc) {
          case '"': out += '"'; break;
          case '\\': out += '\\'; break;
          case '/': out += '/'; break;
          case 'b': out += '\b'; break;
          case 'f': out += '\f'; break;
          case 'n': out += '\n'; break;
          case 'r': out += '\r'; break;
          case 't': out += '\t'; break;
          case 'u': {
            let hex = EMPTY;
            for (let i = 0; i < 4; i += 1) {
              const h = text[pos];
              if (!isHexDigit(h)) fail('PARSE_ERROR', 'invalid \\u escape');
              hex += h;
              advance();
            }
            out += String.fromCharCode(parseInt(hex, 16));
            break;
          }
          default:
            fail('PARSE_ERROR', `invalid escape \\${esc === undefined ? '' : esc}`);
        }
        continue;
      }
      if (ch.charCodeAt(0) < 0x20) fail('PARSE_ERROR', 'unescaped control character in string');
      out += ch;
      advance();
    }
  }

  function parseNumber(valuePath) {
    const start = pos;
    if (text[pos] === '-') advance();
    if (!isDigit(text[pos])) fail('PARSE_ERROR', 'invalid number');
    if (text[pos] === '0') advance();
    else {
      while (isDigit(text[pos])) advance();
    }
    if (text[pos] === '.') {
      advance();
      if (!isDigit(text[pos])) fail('PARSE_ERROR', 'invalid number: expected digit after decimal point');
      while (isDigit(text[pos])) advance();
    }
    const expCh = text[pos];
    if (expCh === 'e' || expCh === 'E') {
      advance();
      if (text[pos] === '+' || text[pos] === '-') advance();
      if (!isDigit(text[pos])) fail('PARSE_ERROR', 'invalid exponent in number');
      while (isDigit(text[pos])) advance();
    }
    const raw = text.slice(start, pos);
    const num = Number(raw);
    if (!Number.isFinite(num)) fail('PARSE_ERROR', `invalid number ${raw}`);
    return num;
  }

  function parseArray(valuePath) {
    advance(); // '['
    const arr = [];
    skipWhitespace();
    if (text[pos] === ']') {
      advance();
      return arr;
    }
    while (true) {
      arr.push(parseValue(`${valuePath}[${arr.length}]`));
      skipWhitespace();
      const ch = text[pos];
      if (ch === ',') {
        advance();
        continue;
      }
      if (ch === ']') {
        advance();
        return arr;
      }
      fail('PARSE_ERROR', `expected ',' or ']' but found ${JSON.stringify(ch)}`);
    }
  }

  function parseObject(valuePath) {
    advance(); // '{'
    const obj = {};
    skipWhitespace();
    if (text[pos] === '}') {
      advance();
      return obj;
    }
    while (true) {
      skipWhitespace();
      if (text[pos] !== '"') fail('PARSE_ERROR', 'expected object key string');
      const key = parseString(valuePath);
      skipWhitespace();
      if (text[pos] !== ':') fail('PARSE_ERROR', `expected ':' after key ${JSON.stringify(key)}`);
      advance();
      if (Object.prototype.hasOwnProperty.call(obj, key)) {
        fail('DUPLICATE_KEY', `duplicate object key ${JSON.stringify(key)}`);
      }
      pathStack.push(key);
      obj[key] = parseValue(`${valuePath}.${key}`);
      pathStack.pop();
      skipWhitespace();
      const ch = text[pos];
      if (ch === ',') {
        advance();
        continue;
      }
      if (ch === '}') {
        advance();
        return obj;
      }
      fail('PARSE_ERROR', `expected ',' or '}' but found ${JSON.stringify(ch)}`);
    }
  }

  skipWhitespace();
  const value = parseValue('$');
  skipWhitespace();
  if (pos < text.length) {
    fail('PARSE_ERROR', `trailing content at position ${pos}`);
  }
  return value;
}

function formatNumber(n) {
  if (Object.is(n, -0)) return '-0';
  return String(n);
}

export function stringifyJson(value, { indent = 2 } = {}) {
  const seen = new WeakSet();

  function write(out, v, level) {
    if (v === null) {
      out.push('null');
      return;
    }
    switch (typeof v) {
      case 'boolean':
        out.push(v ? 'true' : 'false');
        return;
      case 'number':
        if (!Number.isFinite(v)) throw new JsonError('SERIALIZE_ERROR', 'cannot serialize non-finite number');
        out.push(formatNumber(v));
        return;
      case 'string':
        out.push(encodeString(v));
        return;
      case 'object':
        break;
      default:
        throw new JsonError('SERIALIZE_ERROR', `cannot serialize value of type ${typeof v}`);
    }
    if (Array.isArray(v)) {
      if (seen.has(v)) throw new JsonError('SERIALIZE_ERROR', 'cyclic structure cannot be serialized');
      seen.add(v);
      if (v.length === 0) {
        out.push('[]');
        return;
      }
      out.push('[');
      for (let i = 0; i < v.length; i += 1) {
        if (i > 0) out.push(',');
        if (indent !== 0) out.push('\n', ' '.repeat(indent * (level + 1)));
        write(out, v[i], level + 1);
      }
      if (indent !== 0) out.push('\n', ' '.repeat(indent * level));
      out.push(']');
      return;
    }
    if (seen.has(v)) throw new JsonError('SERIALIZE_ERROR', 'cyclic structure cannot be serialized');
    seen.add(v);
    const keys = Object.keys(v);
    if (keys.length === 0) {
      out.push('{}');
      return;
    }
    out.push('{');
    for (let i = 0; i < keys.length; i += 1) {
      const key = keys[i];
      if (i > 0) out.push(',');
      if (indent !== 0) out.push('\n', ' '.repeat(indent * (level + 1)));
      out.push(encodeString(key), ':');
      if (indent !== 0) out.push(' ');
      write(out, v[key], level + 1);
    }
    if (indent !== 0) out.push('\n', ' '.repeat(indent * level));
    out.push('}');
  }

  const out = [];
  write(out, value, 0);
  return out.join(EMPTY) + (indent !== 0 ? '\n' : '');
}

function encodeString(s) {
  let out = '"';
  for (const ch of s) {
    const code = ch.codePointAt(0);
    if (ch === '"') out += '\\"';
    else if (ch === '\\') out += '\\\\';
    else if (code === 0x08) out += '\\b';
    else if (code === 0x0c) out += '\\f';
    else if (code === 0x0a) out += '\\n';
    else if (code === 0x0d) out += '\\r';
    else if (code === 0x09) out += '\\t';
    else if (code < 0x20) out += `\\u${code.toString(16).padStart(4, '0')}`;
    else out += ch;
  }
  return out + '"';
}
