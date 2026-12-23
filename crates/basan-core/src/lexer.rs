use crate::diag::{Diag, Span};
use crate::lang::{self, Keyword};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Punct {
    LParen,
    RParen,
    LBrace,
    RBrace,
    LBracket,
    RBracket,
    Comma,
    Colon,
    ColonColon,
    Semi,
    Arrow,
    FatArrow,
    Dot,
    DotDot,
    DotDotEq,
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Eq,
    EqEq,
    NotEq,
    Lt,
    LtEq,
    Gt,
    GtEq,
    AndAnd,
    OrOr,
    Bang,
    Question,
}

impl Punct {
    pub fn text(self) -> &'static str {
        match self {
            Punct::LParen => "(",
            Punct::RParen => ")",
            Punct::LBrace => "{",
            Punct::RBrace => "}",
            Punct::LBracket => "[",
            Punct::RBracket => "]",
            Punct::Comma => ",",
            Punct::Colon => ":",
            Punct::ColonColon => "::",
            Punct::Semi => ";",
            Punct::Arrow => "->",
            Punct::FatArrow => "=>",
            Punct::Dot => ".",
            Punct::DotDot => "..",
            Punct::DotDotEq => "..=",
            Punct::Plus => "+",
            Punct::Minus => "-",
            Punct::Star => "*",
            Punct::Slash => "/",
            Punct::Percent => "%",
            Punct::Eq => "=",
            Punct::EqEq => "==",
            Punct::NotEq => "!=",
            Punct::Lt => "<",
            Punct::LtEq => "<=",
            Punct::Gt => ">",
            Punct::GtEq => ">=",
            Punct::AndAnd => "&&",
            Punct::OrOr => "||",
            Punct::Bang => "!",
            Punct::Question => "?",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Tok {
    Ident(String),
    Int(i64),
    Float(f64),
    Str(String),
    Kw(Keyword),
    Punct(Punct),
    Eof,
}

impl Tok {
    pub fn describe(&self) -> String {
        match self {
            Tok::Ident(s) => format!("identifier `{s}`"),
            Tok::Int(n) => format!("number `{n}`"),
            Tok::Float(n) => format!("number `{n}`"),
            Tok::Str(_) => "string literal".to_string(),
            Tok::Kw(k) => format!("keyword `{}`", keyword_name(*k)),
            Tok::Punct(p) => format!("`{}`", p.text()),
            Tok::Eof => "end of file".to_string(),
        }
    }
}

fn keyword_name(k: Keyword) -> &'static str {
    match k {
        Keyword::Fn => "fn",
        Keyword::Let => "let",
        Keyword::Mut => "mut",
        Keyword::If => "if",
        Keyword::Else => "else",
        Keyword::While => "while",
        Keyword::For => "for",
        Keyword::In => "in",
        Keyword::Return => "return",
        Keyword::Break => "break",
        Keyword::Continue => "continue",
        Keyword::True => "true",
        Keyword::False => "false",
        Keyword::Print => "print",
        Keyword::Struct => "struct",
        Keyword::Enum => "enum",
        Keyword::Trait => "trait",
        Keyword::Impl => "impl",
        Keyword::Import => "import",
        Keyword::Extern => "extern",
        Keyword::Match => "match",
        Keyword::TypeInt => "int",
        Keyword::TypeBool => "bool",
        Keyword::TypeString => "string",
        Keyword::TypeFloat => "float",
    }
}

#[derive(Clone, Debug)]
pub struct Token {
    pub tok: Tok,
    pub span: Span,
}

/// Map common full-width CJK punctuation to ASCII. Applied outside string
/// literals only, so user data is never rewritten.
fn normalize(c: char) -> char {
    match c {
        '，' => ',',
        '；' | '。' => ';',
        '：' => ':',
        '（' => '(',
        '）' => ')',
        '｛' => '{',
        '｝' => '}',
        '［' | '【' => '[',
        '］' | '】' => ']',
        '＋' => '+',
        '－' => '-',
        '＊' => '*',
        '／' => '/',
        '％' => '%',
        '＝' => '=',
        '＜' => '<',
        '＞' => '>',
        '！' => '!',
        '？' => '?',
        '＆' => '&',
        '｜' => '|',
        '→' => '-',
        other => other,
    }
}

fn fw_digit(c: char) -> Option<char> {
    match c {
        '０'..='９' => char::from_u32('0' as u32 + (c as u32 - '０' as u32)),
        _ => None,
    }
}

/// Chinese logical operators. They are words in the lexer but punctuation to
/// the parser, so `若 a 或 b` and `若 a && b` are the same AST.
fn logic_punct(word: &str) -> Option<Punct> {
    match word {
        "或" | "或者" => Some(Punct::OrOr),
        "且" | "并且" => Some(Punct::AndAnd),
        "非" => Some(Punct::Bang),
        _ => None,
    }
}

enum Split {
    Kw(Keyword),
    Punct(Punct),
}

/// Find the leftmost keyword or logical operator inside a non-ASCII word,
/// preferring the longest match at that position. This lets `逐x于xs`,
/// `x于xs` and `a或b` lex without spaces.
fn next_split(word: &str) -> Option<(usize, usize, Split)> {
    let mut positions: Vec<usize> = word.char_indices().map(|(i, _)| i).collect();
    positions.push(word.len());
    for (idx, &start) in positions.iter().enumerate().take(positions.len() - 1) {
        let mut best: Option<(usize, Split)> = None;
        for &end in positions.iter().skip(idx + 1) {
            let part = &word[start..end];
            if let Some(kw) = lang::lookup(part) {
                best = Some((end, Split::Kw(kw)));
            } else if let Some(p) = logic_punct(part) {
                best = Some((end, Split::Punct(p)));
            }
        }
        if let Some((end, split)) = best {
            return Some((start, end, split));
        }
    }
    None
}

/// A Chinese identifier must not be split just because it starts with a
/// keyword (`命令`, `配置`, `当前`, `构建报告`). Only split the few no-space
/// compounds that are unambiguous in practice: `否则若`, `逐项于xs`, and a
/// control keyword immediately before `{` or `(` (`若条件{`, `函名(`).
fn split_cjk_word(word: &str, next: Option<char>) -> Option<Vec<Tok>> {
    // `否则若` / `否则如果` are the common no-space else-if forms.
    if let Some(rest) = word
        .strip_prefix("否则若")
        .or_else(|| word.strip_prefix("否则如果"))
    {
        let mut out = vec![Tok::Kw(Keyword::Else), Tok::Kw(Keyword::If)];
        if !rest.is_empty() {
            out.push(Tok::Ident(rest.to_string()));
        }
        return Some(out);
    }
    // `逐项于xs` and `逐 x 于 xs` without spaces.
    if word.starts_with('逐') {
        if let Some(pos) = word.find('于') {
            let mid_start = '逐'.len_utf8();
            if pos > mid_start {
                let mid = &word[mid_start..pos];
                let rest = &word[pos + '于'.len_utf8()..];
                let mut out = vec![
                    Tok::Kw(Keyword::For),
                    Tok::Ident(mid.to_string()),
                    Tok::Kw(Keyword::In),
                ];
                if !rest.is_empty() {
                    out.push(Tok::Ident(rest.to_string()));
                }
                return Some(out);
            }
        }
    }
    // A control keyword followed immediately by a block or call:
    // `若条件{`, `当条件{`, `函名(`, `构名{`.
    if matches!(next, Some('{') | Some('(')) {
        for (prefix, kw) in [
            ("如果", Keyword::If),
            ("若", Keyword::If),
            ("当", Keyword::While),
        ] {
            if let Some(rest) = word.strip_prefix(prefix) {
                if !rest.is_empty() {
                    return Some(vec![Tok::Kw(kw), Tok::Ident(rest.to_string())]);
                }
            }
        }
    }
    if matches!(next, Some('(')) {
        if let Some(rest) = word.strip_prefix("函") {
            if !rest.is_empty() {
                return Some(vec![
                    Tok::Kw(Keyword::Fn),
                    Tok::Ident(rest.to_string()),
                ]);
            }
        }
    }
    if matches!(next, Some('{')) {
        for (prefix, kw) in [
            ("枚举", Keyword::Enum),
            ("枚", Keyword::Enum),
            ("匹配", Keyword::Match),
            ("匹", Keyword::Match),
            ("构", Keyword::Struct),
        ] {
            if let Some(rest) = word.strip_prefix(prefix) {
                if !rest.is_empty() {
                    return Some(vec![Tok::Kw(kw), Tok::Ident(rest.to_string())]);
                }
            }
        }
    }
    // A no-space statement at the end of a block: `印项}`, `返值}`.
    if matches!(next, Some('}') | Some(';')) {
        for (prefix, kw) in [("印", Keyword::Print), ("返", Keyword::Return)] {
            if let Some(rest) = word.strip_prefix(prefix) {
                if !rest.is_empty() {
                    return Some(vec![Tok::Kw(kw), Tok::Ident(rest.to_string())]);
                }
            }
        }
    }
    // Logic operators inside a CJK run (`甲或乙`, `非甲`) still split without
    // spaces. Keyword matches are ignored here to protect identifiers.
    if let Some((start, end, Split::Punct(p))) = next_split(word) {
        let mut out = Vec::new();
        if start > 0 {
            out.push(Tok::Ident(word[..start].to_string()));
        }
        out.push(Tok::Punct(p));
        let rest = &word[end..];
        if !rest.is_empty() {
            out.push(Tok::Ident(rest.to_string()));
        }
        return Some(out);
    }
    None
}

pub fn lex(source: &str) -> Result<Vec<Token>, Diag> {
    Lexer::new(source, 1).run()
}

/// Lex a file that is part of a multi-file project. `start_line` offsets every
/// span so merged diagnostics stay unique across files.
pub fn lex_at(source: &str, start_line: u32) -> Result<Vec<Token>, Diag> {
    Lexer::new(source, start_line).run()
}

struct Lexer {
    chars: Vec<char>,
    pos: usize,
    line: u32,
    col: u32,
}

impl Lexer {
    fn new(source: &str, start_line: u32) -> Self {
        Lexer {
            chars: source.chars().collect(),
            pos: 0,
            line: start_line,
            col: 1,
        }
    }

    fn span(&self) -> Span {
        Span::new(self.line, self.col)
    }

    fn peek(&self, offset: usize) -> Option<char> {
        self.chars.get(self.pos + offset).copied()
    }

    fn bump(&mut self) -> Option<char> {
        let c = self.peek(0)?;
        self.pos += 1;
        if c == '\n' {
            self.line += 1;
            self.col = 1;
        } else {
            self.col += 1;
        }
        Some(c)
    }

    fn run(mut self) -> Result<Vec<Token>, Diag> {
        let mut tokens = Vec::new();
        loop {
            self.skip_trivia()?;
            let span = self.span();
            let Some(raw) = self.peek(0) else {
                tokens.push(Token {
                    tok: Tok::Eof,
                    span,
                });
                return Ok(tokens);
            };

            if raw == '"' || raw == '“' || raw == '”' {
                let value = self.read_string(span)?;
                tokens.push(Token {
                    tok: Tok::Str(value),
                    span,
                });
                continue;
            }

            // A backtick string is raw: no escape processing and no
            // interpolation, so JSON braces and Windows paths stay literal.
            if raw == '`' {
                let value = self.read_raw_string(span)?;
                tokens.push(Token {
                    tok: Tok::Str(value),
                    span,
                });
                continue;
            }

            if raw.is_ascii_digit() || fw_digit(raw).is_some() {
                let tok = self.read_number(span)?;
                tokens.push(Token { tok, span });
                continue;
            }

            let next = self.peek(1);
            let compact_mut_word = raw == '设'
                && match next {
                    None => true,
                    // `设` + ASCII identifier is `设 mut`, while `设备` stays
                    // a Chinese identifier.
                    Some(c) => !(c == '_' || (c.is_alphanumeric() && !c.is_ascii())),
                };
            if compact_mut_word {
                // `设` is a one-token spelling of `令 变` when it stands alone.
                // An identifier such as `设备` must stay an identifier.
                self.bump();
                tokens.push(Token {
                    tok: Tok::Kw(Keyword::Let),
                    span,
                });
                tokens.push(Token {
                    tok: Tok::Kw(Keyword::Mut),
                    span,
                });
                continue;
            }

            if raw == '_' || raw.is_alphabetic() {
                let word = self.read_ident();
                // ASCII identifiers must not be split on keyword prefixes:
                // `inner` is not `in` + `ner`.
                if word.is_ascii() {
                    let tok = match lang::lookup(&word) {
                        Some(kw) => Tok::Kw(kw),
                        None => Tok::Ident(word),
                    };
                    tokens.push(Token { tok, span });
                    continue;
                }
                // An all-CJK run is an identifier unless the whole run is a
                // keyword or one of the unambiguous no-space compounds. This
                // keeps `命令`, `配置` and `构建报告` intact.
                if !word.chars().any(|c| c.is_ascii()) {
                    if let Some(kw) = lang::lookup(&word) {
                        tokens.push(Token {
                            tok: Tok::Kw(kw),
                            span,
                        });
                        continue;
                    }
                    if lang::canonical_builtin(&word).is_some() {
                        tokens.push(Token {
                            tok: Tok::Ident(word),
                            span,
                        });
                        continue;
                    }
                    // Builtin aliases are atomic: `解包或` must not split on `或`.
                    if lang::canonical_builtin(&word).is_some() {
                        tokens.push(Token {
                            tok: Tok::Ident(word),
                            span,
                        });
                        continue;
                    }
                    if let Some(toks) = split_cjk_word(&word, self.peek(0)) {
                        for tok in toks {
                            tokens.push(Token { tok, span });
                        }
                        continue;
                    }
                    tokens.push(Token {
                        tok: Tok::Ident(word),
                        span,
                    });
                    continue;
                }
                // Chinese code is commonly written without spaces between a
                // keyword and its operand (`若n%2==0`, `否则若`, `返r`). Split
                // the longest keyword prefix and keep the rest as an
                // identifier. `设备` stays one identifier because `设` is not
                // in the keyword table.
                let mut rest = word.as_str();
                while !rest.is_empty() {
                    if let Some(kw) = lang::lookup(rest) {
                        tokens.push(Token {
                            tok: Tok::Kw(kw),
                            span,
                        });
                        break;
                    }
                    if let Some(p) = logic_punct(rest) {
                        tokens.push(Token {
                            tok: Tok::Punct(p),
                            span,
                        });
                        break;
                    }
                    // Builtin aliases are atomic: `转串` must not split into
                    // `转` + the `串` type keyword.
                    if lang::canonical_builtin(rest).is_some() {
                        tokens.push(Token {
                            tok: Tok::Ident(rest.to_string()),
                            span,
                        });
                        break;
                    }
                    // The remainder after a Chinese keyword can be ASCII
                    // (`函main`, `逐x于xs`). Treat it atomically; `main` must
                    // not split on the `in` keyword.
                    if rest.is_ascii() {
                        let tok = if !rest.is_empty()
                            && rest.chars().all(|c| c.is_ascii_digit() || c == '_')
                        {
                            match rest.replace('_', "").parse::<i64>() {
                                Ok(n) => Tok::Int(n),
                                Err(_) => Tok::Ident(rest.to_string()),
                            }
                        } else {
                            Tok::Ident(rest.to_string())
                        };
                        tokens.push(Token { tok, span });
                        break;
                    }
                    if let Some((start, end, split)) = next_split(rest) {
                        if start > 0 {
                            tokens.push(Token {
                                tok: Tok::Ident(rest[..start].to_string()),
                                span,
                            });
                        }
                        tokens.push(Token {
                            tok: match split {
                                Split::Kw(kw) => Tok::Kw(kw),
                                Split::Punct(p) => Tok::Punct(p),
                            },
                            span,
                        });
                        rest = &rest[end..];
                        continue;
                    }
                    let tok = if !rest.is_empty()
                        && rest.chars().all(|c| c.is_ascii_digit() || c == '_')
                    {
                        match rest.replace('_', "").parse::<i64>() {
                            Ok(n) => Tok::Int(n),
                            Err(_) => Tok::Ident(rest.to_string()),
                        }
                    } else {
                        Tok::Ident(rest.to_string())
                    };
                    tokens.push(Token { tok, span });
                    break;
                }
                continue;
            }

            let c = normalize(raw);
            self.bump();
            let punct = match c {
                '(' => Punct::LParen,
                ')' => Punct::RParen,
                '{' => Punct::LBrace,
                '}' => Punct::RBrace,
                '[' => Punct::LBracket,
                ']' => Punct::RBracket,
                ',' => Punct::Comma,
                ':' => {
                    if self.peek(0) == Some(':') {
                        self.bump();
                        Punct::ColonColon
                    } else {
                        Punct::Colon
                    }
                }
                ';' => Punct::Semi,
                '+' => Punct::Plus,
                '*' => Punct::Star,
                '/' => Punct::Slash,
                '%' => Punct::Percent,
                '=' => {
                    if self.peek(0) == Some('=') {
                        self.bump();
                        Punct::EqEq
                    } else if self.peek(0) == Some('>') {
                        self.bump();
                        Punct::FatArrow
                    } else {
                        Punct::Eq
                    }
                }
                '!' => {
                    if self.peek(0) == Some('=') {
                        self.bump();
                        Punct::NotEq
                    } else {
                        Punct::Bang
                    }
                }
                '?' => Punct::Question,
                '<' => {
                    if self.peek(0) == Some('=') {
                        self.bump();
                        Punct::LtEq
                    } else {
                        Punct::Lt
                    }
                }
                '>' => {
                    if self.peek(0) == Some('=') {
                        self.bump();
                        Punct::GtEq
                    } else {
                        Punct::Gt
                    }
                }
                '&' => {
                    if self.peek(0) == Some('&') {
                        self.bump();
                        Punct::AndAnd
                    } else {
                        return Err(
                            Diag::new(span, "unexpected `&`").with_hint("use `&&` for logical and")
                        );
                    }
                }
                '|' => {
                    if self.peek(0) == Some('|') {
                        self.bump();
                        Punct::OrOr
                    } else {
                        return Err(
                            Diag::new(span, "unexpected `|`").with_hint("use `||` for logical or")
                        );
                    }
                }
                '-' => {
                    if self.peek(0) == Some('>') {
                        self.bump();
                        Punct::Arrow
                    } else {
                        Punct::Minus
                    }
                }
                '.' => {
                    if self.peek(0) == Some('.') {
                        self.bump();
                        if self.peek(0) == Some('=') {
                            self.bump();
                            Punct::DotDotEq
                        } else {
                            // `..<` is a Rust-shaped exclusive range.
                            if self.peek(0) == Some('<') {
                                self.bump();
                            }
                            Punct::DotDot
                        }
                    } else {
                        Punct::Dot
                    }
                }
                other => {
                    let diag = Diag::new(span, format!("unexpected character `{other}`"));
                    let diag = match other {
                        '\'' => diag.with_hint(
                            "character literals are not supported; use a double-quoted string and `char_at(s, i)`",
                        ),
                        _ => diag,
                    };
                    return Err(diag);
                }
            };
            tokens.push(Token {
                tok: Tok::Punct(punct),
                span,
            });
        }
    }

    fn skip_trivia(&mut self) -> Result<(), Diag> {
        loop {
            match self.peek(0) {
                Some(c) if c.is_whitespace() => {
                    self.bump();
                }
                // Windows editors often save a UTF-8 BOM; ignore it.
                Some('\u{feff}') => {
                    self.bump();
                }
                Some('#') => {
                    while let Some(c) = self.peek(0) {
                        self.bump();
                        if c == '\n' {
                            break;
                        }
                    }
                }
                Some('/') if self.peek(1) == Some('/') => {
                    while let Some(c) = self.peek(0) {
                        self.bump();
                        if c == '\n' {
                            break;
                        }
                    }
                }
                Some('/') if self.peek(1) == Some('*') => {
                    let start = self.span();
                    self.bump();
                    self.bump();
                    let mut depth = 1usize;
                    while depth > 0 {
                        match (self.peek(0), self.peek(1)) {
                            (Some('/'), Some('*')) => {
                                self.bump();
                                self.bump();
                                depth += 1;
                            }
                            (Some('*'), Some('/')) => {
                                self.bump();
                                self.bump();
                                depth -= 1;
                            }
                            (Some(_), _) => {
                                self.bump();
                            }
                            (None, _) => {
                                return Err(Diag::new(start, "unterminated block comment"));
                            }
                        }
                    }
                }
                _ => return Ok(()),
            }
        }
    }

    fn read_ident(&mut self) -> String {
        let mut s = String::new();
        while let Some(c) = self.peek(0) {
            if c == '_' || c.is_alphanumeric() {
                s.push(c);
                self.bump();
            } else {
                break;
            }
        }
        s
    }

    fn read_number(&mut self, span: Span) -> Result<Tok, Diag> {
        let mut raw = String::new();
        let mut is_float = false;
        while let Some(c) = self.peek(0) {
            if let Some(d) = fw_digit(c) {
                raw.push(d);
                self.bump();
            } else if c.is_ascii_digit() {
                raw.push(c);
                self.bump();
            } else if c == '_' {
                self.bump();
            } else if c == '.' && !is_float {
                // Only a dot followed by a digit is a float; `0..n` stays a
                // range and `x.field` is a field access.
                let digit_next = match self.peek(1) {
                    Some(next) => next.is_ascii_digit() || fw_digit(next).is_some(),
                    None => false,
                };
                if !digit_next {
                    break;
                }
                is_float = true;
                raw.push('.');
                self.bump();
            } else {
                break;
            }
        }
        if is_float {
            raw.parse::<f64>()
                .map(Tok::Float)
                .map_err(|_| Diag::new(span, format!("invalid float literal `{raw}`")))
        } else {
            raw.parse::<i64>()
                .map(Tok::Int)
                .map_err(|_| Diag::new(span, format!("integer literal `{raw}` does not fit in 64 bits")))
        }
    }

    fn read_raw_string(&mut self, start: Span) -> Result<String, Diag> {
        self.bump(); // opening backtick
        let mut value = String::new();
        loop {
            match self.bump() {
                Some('`') => return Ok(value),
                // `{{`/`}}` are the parser's literal-brace escape, so double
                // braces here to keep them literal.
                Some('{') => {
                    value.push('{');
                    value.push('{');
                }
                Some('}') => {
                    value.push('}');
                    value.push('}');
                }
                Some(c) => value.push(c),
                None => return Err(Diag::new(start, "unterminated raw string literal")),
            }
        }
    }

    fn read_string(&mut self, start: Span) -> Result<String, Diag> {
        self.bump(); // opening quote
        let mut value = String::new();
        loop {
            match self.bump() {
                Some('"') | Some('“') | Some('”') => return Ok(value),
                Some('\\') => match self.bump() {
                    Some('n') => value.push('\n'),
                    Some('t') => value.push('\t'),
                    Some('r') => value.push('\r'),
                    Some('0') => value.push('\0'),
                    Some('\\') => value.push('\\'),
                    Some('"') => value.push('"'),
                    Some('\'') => value.push('\''),
                    Some(other) => {
                        return Err(Diag::new(
                            self.span(),
                            format!("unknown escape `\\{other}`"),
                        ));
                    }
                    None => return Err(Diag::new(start, "unterminated string literal")),
                },
                Some('\n') => value.push('\n'),
                Some('\r') => {}
                Some(c) => value.push(c),
                None => return Err(Diag::new(start, "unterminated string literal")),
            }
        }
    }
}
