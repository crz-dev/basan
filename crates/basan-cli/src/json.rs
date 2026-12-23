//! Small JSON reader/writer for the language server protocol.
//!
//! Xuan has no dependencies, so the LSP transport carries its own JSON support.
//! Only the values LSP needs are represented: objects, arrays, strings, numbers,
//! booleans and null.

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<Value>),
    Obj(Vec<(String, Value)>),
}

impl Value {
    pub fn get(&self, key: &str) -> Option<&Value> {
        match self {
            Value::Obj(entries) => entries
                .iter()
                .find(|(name, _)| name == key)
                .map(|(_, value)| value),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::Str(value) => Some(value),
            _ => None,
        }
    }

    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Value::Num(value) if value.is_finite() => Some(*value as i64),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Value::Bool(value) => Some(*value),
            _ => None,
        }
    }

    pub fn as_array(&self) -> Option<&[Value]> {
        match self {
            Value::Arr(values) => Some(values),
            _ => None,
        }
    }
}

#[allow(dead_code)]
pub fn null() -> Value {
    Value::Null
}

pub fn bool(value: bool) -> Value {
    Value::Bool(value)
}

pub fn int(value: i64) -> Value {
    Value::Num(value as f64)
}

pub fn str(value: impl Into<String>) -> Value {
    Value::Str(value.into())
}

pub fn arr(values: Vec<Value>) -> Value {
    Value::Arr(values)
}

pub fn obj(entries: Vec<(&str, Value)>) -> Value {
    Value::Obj(
        entries
            .into_iter()
            .map(|(key, value)| (key.to_string(), value))
            .collect(),
    )
}

pub fn obj_owned(entries: Vec<(String, Value)>) -> Value {
    Value::Obj(entries)
}

pub fn to_string(value: &Value) -> String {
    let mut out = String::new();
    write_value(value, &mut out);
    out
}

fn write_value(value: &Value, out: &mut String) {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(value) => out.push_str(if *value { "true" } else { "false" }),
        Value::Num(value) => {
            if !value.is_finite() {
                out.push_str("null");
            } else if value.fract() == 0.0 && value.abs() < 9_007_199_254_740_992.0 {
                out.push_str(&(*value as i64).to_string());
            } else {
                out.push_str(&value.to_string());
            }
        }
        Value::Str(value) => write_string(value, out),
        Value::Arr(values) => {
            out.push('[');
            for (index, value) in values.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                write_value(value, out);
            }
            out.push(']');
        }
        Value::Obj(entries) => {
            out.push('{');
            for (index, (key, value)) in entries.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                write_string(key, out);
                out.push(':');
                write_value(value, out);
            }
            out.push('}');
        }
    }
}

fn write_string(value: &str, out: &mut String) {
    out.push('"');
    for c in value.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{0008}' => out.push_str("\\b"),
            '\u{000c}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

pub fn parse(text: &str) -> Result<Value, String> {
    let mut parser = Parser {
        chars: text.chars().peekable(),
        pos: 0,
    };
    parser.skip_ws();
    let value = parser.value()?;
    parser.skip_ws();
    if parser.chars.peek().is_some() {
        return Err(format!("trailing characters at {}", parser.pos));
    }
    Ok(value)
}

struct Parser<'a> {
    chars: std::iter::Peekable<std::str::Chars<'a>>,
    pos: usize,
}

impl Parser<'_> {
    fn skip_ws(&mut self) {
        while matches!(self.chars.peek(), Some(' ' | '\t' | '\n' | '\r')) {
            self.chars.next();
            self.pos += 1;
        }
    }

    fn value(&mut self) -> Result<Value, String> {
        self.skip_ws();
        match self.chars.peek() {
            Some('{') => self.object(),
            Some('[') => self.array(),
            Some('"') => self.string().map(Value::Str),
            Some('t') => self.literal("true", Value::Bool(true)),
            Some('f') => self.literal("false", Value::Bool(false)),
            Some('n') => self.literal("null", Value::Null),
            Some('-' | '0'..='9') => self.number(),
            Some(other) => Err(format!("unexpected `{other}` at {}", self.pos)),
            None => Err("unexpected end of JSON".to_string()),
        }
    }

    fn literal(&mut self, word: &str, value: Value) -> Result<Value, String> {
        for expected in word.chars() {
            match self.chars.next() {
                Some(found) if found == expected => self.pos += 1,
                _ => return Err(format!("invalid literal at {}", self.pos)),
            }
        }
        Ok(value)
    }

    fn string(&mut self) -> Result<String, String> {
        self.chars.next();
        self.pos += 1;
        let mut out = String::new();
        loop {
            match self.chars.next() {
                Some('"') => {
                    self.pos += 1;
                    return Ok(out);
                }
                Some('\\') => {
                    self.pos += 1;
                    let escape = self
                        .chars
                        .next()
                        .ok_or_else(|| "unterminated escape".to_string())?;
                    self.pos += 1;
                    match escape {
                        '"' => out.push('"'),
                        '\\' => out.push('\\'),
                        '/' => out.push('/'),
                        'b' => out.push('\u{0008}'),
                        'f' => out.push('\u{000c}'),
                        'n' => out.push('\n'),
                        'r' => out.push('\r'),
                        't' => out.push('\t'),
                        'u' => {
                            let high = self.hex4()?;
                            let code = if (0xD800..=0xDBFF).contains(&high) {
                                if self.chars.next() != Some('\\') || self.chars.next() != Some('u') {
                                    return Err("unpaired surrogate".to_string());
                                }
                                self.pos += 2;
                                let low = self.hex4()?;
                                if !(0xDC00..=0xDFFF).contains(&low) {
                                    return Err("invalid surrogate pair".to_string());
                                }
                                0x10000 + ((high - 0xD800) << 10) + (low - 0xDC00)
                            } else {
                                high
                            };
                            out.push(
                                char::from_u32(code)
                                    .ok_or_else(|| "invalid unicode escape".to_string())?,
                            );
                        }
                        other => return Err(format!("invalid escape `\\{other}`")),
                    }
                }
                Some(c) if (c as u32) < 0x20 => {
                    return Err(format!("control character at {}", self.pos));
                }
                Some(c) => {
                    out.push(c);
                    self.pos += 1;
                }
                None => return Err("unterminated string".to_string()),
            }
        }
    }

    fn hex4(&mut self) -> Result<u32, String> {
        let mut text = String::new();
        for _ in 0..4 {
            text.push(
                self.chars
                    .next()
                    .ok_or_else(|| "incomplete unicode escape".to_string())?,
            );
            self.pos += 1;
        }
        u32::from_str_radix(&text, 16).map_err(|_| "invalid unicode escape".to_string())
    }

    fn number(&mut self) -> Result<Value, String> {
        let mut text = String::new();
        while matches!(
            self.chars.peek(),
            Some('-' | '+' | '0'..='9' | '.' | 'e' | 'E')
        ) {
            text.push(self.chars.next().unwrap());
            self.pos += 1;
        }
        if text.is_empty() || text == "-" || text == "+" {
            return Err("invalid number".to_string());
        }
        text.parse::<f64>()
            .map(Value::Num)
            .map_err(|_| format!("invalid number `{text}`"))
    }

    fn array(&mut self) -> Result<Value, String> {
        self.chars.next();
        self.pos += 1;
        let mut values = Vec::new();
        self.skip_ws();
        if self.chars.peek() == Some(&']') {
            self.chars.next();
            self.pos += 1;
            return Ok(Value::Arr(values));
        }
        loop {
            values.push(self.value()?);
            self.skip_ws();
            match self.chars.next() {
                Some(',') => {
                    self.pos += 1;
                    self.skip_ws();
                }
                Some(']') => {
                    self.pos += 1;
                    return Ok(Value::Arr(values));
                }
                _ => return Err(format!("expected `,` or `]` at {}", self.pos)),
            }
        }
    }

    fn object(&mut self) -> Result<Value, String> {
        self.chars.next();
        self.pos += 1;
        let mut entries = Vec::new();
        self.skip_ws();
        if self.chars.peek() == Some(&'}') {
            self.chars.next();
            self.pos += 1;
            return Ok(Value::Obj(entries));
        }
        loop {
            self.skip_ws();
            if self.chars.peek() != Some(&'"') {
                return Err(format!("expected a string key at {}", self.pos));
            }
            let key = self.string()?;
            self.skip_ws();
            if self.chars.next() != Some(':') {
                return Err(format!("expected `:` at {}", self.pos));
            }
            self.pos += 1;
            let value = self.value()?;
            entries.push((key, value));
            self.skip_ws();
            match self.chars.next() {
                Some(',') => {
                    self.pos += 1;
                    self.skip_ws();
                }
                Some('}') => {
                    self.pos += 1;
                    return Ok(Value::Obj(entries));
                }
                _ => return Err(format!("expected `,` or `}}` at {}", self.pos)),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_nested_objects_and_escapes() {
        let value = parse(r#"{"a":[1,true,null],"b":{"c":"x\u263a"}}"#).unwrap();
        assert_eq!(value.get("a").unwrap().as_array().unwrap().len(), 3);
        assert_eq!(
            value
                .get("b")
                .unwrap()
                .get("c")
                .unwrap()
                .as_str()
                .unwrap(),
            "x☺"
        );
    }

    #[test]
    fn serializes_strings_and_numbers() {
        let value = obj(vec![
            ("method", str("x")),
            ("id", int(7)),
            ("ok", bool(true)),
            ("items", arr(vec![null()])),
        ]);
        let text = to_string(&value);
        assert_eq!(text, r#"{"method":"x","id":7,"ok":true,"items":[null]}"#);
        assert_eq!(parse(&text).unwrap(), value);
    }

    #[test]
    fn rejects_trailing_text() {
        assert!(parse("{}x").is_err());
        assert!(parse(r#""\uD800""#).is_err());
    }
}
