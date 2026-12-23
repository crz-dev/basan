use crate::ast::*;
use crate::diag::{Diag, Span};
use crate::lang::Keyword;
use crate::lexer::{Punct, Tok, Token};

fn is_ident_text(text: &str) -> bool {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) if first == '_' || first.is_alphabetic() => {}
        _ => return false,
    }
    chars.all(|c| c == '_' || c.is_alphanumeric())
}

pub fn parse(tokens: &[Token]) -> Result<Module, Diag> {
    Parser {
        toks: tokens,
        pos: 0,
        next_expr_id: 0,
    }
    .parse_module()
}

struct Parser<'a> {
    toks: &'a [Token],
    pos: usize,
    next_expr_id: u32,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> &'a Tok {
        &self.toks[self.pos.min(self.toks.len() - 1)].tok
    }

    fn peek_n(&self, n: usize) -> &'a Tok {
        &self.toks[(self.pos + n).min(self.toks.len() - 1)].tok
    }

    fn span(&self) -> Span {
        self.toks[self.pos.min(self.toks.len() - 1)].span
    }

    fn bump(&mut self) -> &'a Token {
        let t = &self.toks[self.pos.min(self.toks.len() - 1)];
        if self.pos < self.toks.len() - 1 {
            self.pos += 1;
        }
        t
    }

    fn at(&self, p: Punct) -> bool {
        matches!(self.peek(), Tok::Punct(q) if *q == p)
    }

    fn at_kw(&self, k: Keyword) -> bool {
        matches!(self.peek(), Tok::Kw(q) if *q == k)
    }

    fn eat(&mut self, p: Punct) -> bool {
        if self.at(p) {
            self.bump();
            true
        } else {
            false
        }
    }

    fn expect(&mut self, p: Punct) -> Result<Span, Diag> {
        if self.at(p) {
            Ok(self.bump().span)
        } else {
            Err(Diag::new(
                self.span(),
                format!("expected `{}`, found {}", p.text(), self.peek().describe()),
            ))
        }
    }

    fn expect_ident(&mut self) -> Result<(String, Span), Diag> {
        match self.peek() {
            Tok::Ident(name) => {
                let name = name.clone();
                let span = self.bump().span;
                Ok((name, span))
            }
            other => Err(Diag::new(
                self.span(),
                format!("expected an identifier, found {}", other.describe()),
            )),
        }
    }

    /// Statements end at `;`, or at the end of a line when the next token
    /// starts a new line. This is what makes compact semicolon-free Xuan parse:
    /// `设 t = 0` newline `逐 x 于 xs { ... }`.
    fn end_stmt(&mut self) -> Result<(), Diag> {
        if self.eat(Punct::Semi) {
            return Ok(());
        }
        if matches!(self.peek(), Tok::Punct(Punct::RBrace) | Tok::Eof) {
            return Ok(());
        }
        let prev_line = self.toks[self.pos.saturating_sub(1)].span.line;
        if self.span().line > prev_line {
            return Ok(());
        }
        // A following statement keyword is an unambiguous boundary even on one
        // line: `设 s = "x" 印 s` is common in AI output.
        if starts_statement(self.peek()) {
            return Ok(());
        }
        Err(Diag::new(
            self.span(),
            format!(
                "expected `;` or a new line, found {}",
                self.peek().describe()
            ),
        ))
    }

    fn new_expr(&mut self, kind: ExprKind, span: Span) -> Expr {
        let id = self.next_expr_id;
        self.next_expr_id += 1;
        Expr::new(kind, span, id)
    }

    fn parse_module(&mut self) -> Result<Module, Diag> {
        let mut imports = Vec::new();
        let mut externs = Vec::new();
        let mut structs = Vec::new();
        let mut enums = Vec::new();
        let mut traits = Vec::new();
        let mut impls = Vec::new();
        let mut fns = Vec::new();
        while !matches!(self.peek(), Tok::Eof) {
            if self.eat(Punct::Semi) {
                continue;
            }
            // Tolerate a stray Chinese lead-in before a declaration
            // (`理 枚举 E { ... }`, `定义 构 P { ... }`).
            if matches!(self.peek(), Tok::Ident(name) if name == "理" || name == "定义" || name == "声明")
                && matches!(
                    self.peek_n(1),
                    Tok::Kw(
                        Keyword::Enum
                            | Keyword::Struct
                            | Keyword::Fn
                            | Keyword::Trait
                            | Keyword::Impl
                    )
                )
            {
                self.bump();
                continue;
            }
            if self.at_kw(Keyword::Struct) {
                if self.struct_is_enum() {
                    enums.push(self.parse_enum()?);
                } else {
                    structs.push(self.parse_struct()?);
                }
            } else if self.at_kw(Keyword::Enum) {
                enums.push(self.parse_enum()?);
            } else if self.at_kw(Keyword::Trait) {
                traits.push(self.parse_trait()?);
            } else if self.at_kw(Keyword::Impl) {
                impls.push(self.parse_impl()?);
            } else if self.at_kw(Keyword::Import) {
                imports.push(self.parse_import()?);
            } else if self.at_kw(Keyword::Extern) {
                externs.push(self.parse_extern()?);
            } else if self.at_kw(Keyword::Fn) {
                fns.push(self.parse_fn()?);
            } else if self.at_leading_type() {
                fns.push(self.parse_typed_fn()?);
            } else if matches!(self.peek(), Tok::Ident(name) if name == "main")
                && matches!(self.peek_n(1), Tok::Punct(Punct::LParen))
            {
                // A trailing `main()` call is redundant in a single-file
                // program; ignore it rather than treating it as a top-level
                // statement without an entry point.
                self.bump();
                self.bump();
                self.expect(Punct::RParen)?;
                self.end_stmt()?;
            } else if !fns.iter().any(|f| f.name == "main") {
                // Forgiving entry point: a file made only of statements gets an
                // implicit `main`. AI models often omit the wrapper.
                let span = self.span();
                let mut body = Vec::new();
                while !matches!(self.peek(), Tok::Eof) {
                    if self.eat(Punct::Semi) {
                        continue;
                    }
                    body.push(self.parse_stmt()?);
                }
                fns.push(FnDecl {
                    name: "main".to_string(),
                    type_params: Vec::new(),
                    params: Vec::new(),
                    ret: Type::Unit,
                    requires: Vec::new(),
                    ensures: Vec::new(),
                    body,
                    span,
                });
            } else {
                fns.push(self.parse_fn()?);
            }
        }
        Ok(Module {
            imports,
            externs,
            structs,
            enums,
            traits,
            impls,
            fns,
        })
    }

    fn parse_trait(&mut self) -> Result<TraitDecl, Diag> {
        let span = self.span();
        self.bump(); // trait
        let (name, _) = self.expect_ident()?;
        self.expect(Punct::LBrace)?;
        let mut methods = Vec::new();
        while !self.at(Punct::RBrace) {
            if self.eat(Punct::Semi) || self.eat(Punct::Comma) {
                continue;
            }
            if !self.at_kw(Keyword::Fn) {
                return Err(Diag::new(
                    self.span(),
                    format!(
                        "expected a method signature in trait `{name}`, found {}",
                        self.peek().describe()
                    ),
                ));
            }
            self.bump(); // fn
            let (method, mspan) = self.expect_ident()?;
            self.expect(Punct::LParen)?;
            let params = self.parse_trait_params(&name)?;
            self.expect(Punct::RParen)?;
            let ret = if self.eat(Punct::Arrow) {
                self.parse_type()?
            } else {
                Type::Unit
            };
            self.end_stmt()?;
            methods.push(FnDecl {
                name: method,
                type_params: Vec::new(),
                params,
                ret,
                requires: Vec::new(),
                ensures: Vec::new(),
                body: Vec::new(),
                span: mspan,
            });
        }
        self.expect(Punct::RBrace)?;
        Ok(TraitDecl {
            name,
            methods,
            span,
        })
    }

    fn parse_trait_params(&mut self, _trait_name: &str) -> Result<Vec<Param>, Diag> {
        let mut params = Vec::new();
        if self.at(Punct::RParen) {
            return Ok(params);
        }
        match self.peek() {
            Tok::Ident(first) if first == "self" => {
                let (_, pspan) = self.expect_ident()?;
                if self.at(Punct::Colon) {
                    return Err(Diag::new(self.span(), "`self` takes no type annotation"));
                }
                params.push(Param {
                    name: "self".to_string(),
                    ty: Type::Param("Self".to_string()),
                    span: pspan,
                });
            }
            other => {
                return Err(Diag::new(
                    self.span(),
                    format!(
                        "a trait method must start with `self`, found {}",
                        other.describe()
                    ),
                ));
            }
        }
        while self.eat(Punct::Comma) {
            if self.at(Punct::RParen) {
                break;
            }
            let (pname, pspan) = self.expect_ident()?;
            self.expect(Punct::Colon)?;
            let ty = self.parse_type()?;
            params.push(Param {
                name: pname,
                ty,
                span: pspan,
            });
        }
        Ok(params)
    }

    fn parse_impl(&mut self) -> Result<ImplDecl, Diag> {
        let span = self.span();
        self.bump(); // impl
        let (trait_name, _) = self.expect_ident()?;
        if !self.at_kw(Keyword::For) {
            return Err(Diag::new(
                self.span(),
                format!("expected `for` in impl, found {}", self.peek().describe()),
            ));
        }
        self.bump();
        let (type_name, _) = self.expect_ident()?;
        self.expect(Punct::LBrace)?;
        let mut methods = Vec::new();
        while !self.at(Punct::RBrace) {
            if self.eat(Punct::Comma) || self.eat(Punct::Semi) {
                continue;
            }
            if !self.at_kw(Keyword::Fn) {
                return Err(Diag::new(
                    self.span(),
                    format!(
                        "expected a method in `impl {} for {}`, found {}",
                        trait_name,
                        type_name,
                        self.peek().describe()
                    ),
                ));
            }
            methods.push(self.parse_method(&type_name)?);
            self.eat(Punct::Comma);
        }
        self.expect(Punct::RBrace)?;
        Ok(ImplDecl {
            trait_name,
            type_name,
            methods,
            span,
        })
    }

    fn parse_type_names(&mut self) -> Result<Vec<String>, Diag> {
        if !self.eat(Punct::Lt) {
            return Ok(Vec::new());
        }
        let mut names = Vec::new();
        loop {
            let (name, _) = self.expect_ident()?;
            names.push(name);
            if !self.eat(Punct::Comma) {
                break;
            }
            if self.at(Punct::Gt) {
                break;
            }
        }
        self.expect(Punct::Gt)?;
        Ok(names)
    }

    fn parse_type_args(&mut self) -> Result<Vec<Type>, Diag> {
        self.expect(Punct::Lt)?;
        let mut args = Vec::new();
        loop {
            args.push(self.parse_type()?);
            if !self.eat(Punct::Comma) {
                break;
            }
            if self.at(Punct::Gt) {
                break;
            }
        }
        self.expect(Punct::Gt)?;
        Ok(args)
    }

    fn parse_type_params(&mut self) -> Result<Vec<TypeParam>, Diag> {
        if !self.eat(Punct::Lt) {
            return Ok(Vec::new());
        }
        let mut params = Vec::new();
        loop {
            let (name, _) = self.expect_ident()?;
            let mut bounds = Vec::new();
            if self.eat(Punct::Colon) {
                loop {
                    let (bound, _) = self.expect_ident()?;
                    bounds.push(bound);
                    if !self.eat(Punct::Plus) {
                        break;
                    }
                }
            }
            params.push(TypeParam { name, bounds });
            if !self.eat(Punct::Comma) {
                break;
            }
            if self.at(Punct::Gt) {
                break;
            }
        }
        self.expect(Punct::Gt)?;
        Ok(params)
    }

    fn parse_enum(&mut self) -> Result<EnumDecl, Diag> {
        let span = self.span();
        self.bump(); // enum
        let (name, _) = self.expect_ident()?;
        let type_params = self.parse_type_names()?;
        self.expect(Punct::LBrace)?;
        let mut variants = Vec::new();
        let mut methods = Vec::new();
        while !self.at(Punct::RBrace) {
            if self.eat(Punct::Comma) {
                continue;
            }
            if self.at_kw(Keyword::Fn) {
                methods.push(self.parse_method(&name)?);
                self.eat(Punct::Comma);
                continue;
            }
            let (vname, vspan) = self.expect_ident()?;
            let mut payload = Vec::new();
            if self.eat(Punct::LParen) {
                if !self.at(Punct::RParen) {
                    loop {
                        payload.push(self.parse_type()?);
                        if !self.eat(Punct::Comma) {
                            break;
                        }
                        if self.at(Punct::RParen) {
                            break;
                        }
                    }
                }
                self.expect(Punct::RParen)?;
            }
            variants.push(EnumVariant {
                name: vname,
                payload,
                span: vspan,
            });
            self.eat(Punct::Comma);
        }
        self.expect(Punct::RBrace)?;
        Ok(EnumDecl {
            name,
            type_params,
            variants,
            methods,
            span,
        })
    }

    fn parse_extern(&mut self) -> Result<ExternDecl, Diag> {
        let span = self.span();
        self.bump(); // extern
        if !self.at_kw(Keyword::Fn) {
            return Err(Diag::new(
                self.span(),
                format!("expected `fn` after `extern`, found {}", self.peek().describe()),
            ));
        }
        self.bump();
        let (name, _) = self.expect_ident()?;
        self.expect(Punct::LParen)?;
        let params = self.parse_params()?;
        self.expect(Punct::RParen)?;
        let ret = if self.eat(Punct::Arrow) {
            self.parse_type()?
        } else {
            Type::Unit
        };
        self.end_stmt()?;
        Ok(ExternDecl {
            name,
            params,
            ret,
            span,
        })
    }

    fn parse_params(&mut self) -> Result<Vec<Param>, Diag> {
        let mut params = Vec::new();
        if !self.at(Punct::RParen) {
            loop {
                // `fn f(string s)` is Rust-shaped; accept a leading type
                // keyword too, not only the canonical `s: string`.
                if matches!(
                    self.peek(),
                    Tok::Kw(
                        Keyword::TypeInt
                            | Keyword::TypeBool
                            | Keyword::TypeString
                            | Keyword::TypeFloat
                    )
                ) {
                    let ty = self.parse_type()?;
                    let (pname, pspan) = self.expect_ident()?;
                    params.push(Param {
                        name: pname,
                        ty,
                        span: pspan,
                    });
                } else {
                    let (pname, pspan) = self.expect_ident()?;
                    self.expect(Punct::Colon)?;
                    let ty = self.parse_type()?;
                    params.push(Param {
                        name: pname,
                        ty,
                        span: pspan,
                    });
                }
                if !self.eat(Punct::Comma) {
                    break;
                }
                if self.at(Punct::RParen) {
                    break;
                }
            }
        }
        Ok(params)
    }

    fn parse_import(&mut self) -> Result<ImportDecl, Diag> {
        let span = self.span();
        self.bump(); // import
        let path = match self.peek() {
            Tok::Str(path) => {
                let path = path.clone();
                self.bump();
                path
            }
            other => {
                return Err(Diag::new(
                    self.span(),
                    format!(
                        "expected a quoted import path, found {}",
                        other.describe()
                    ),
                )
                .with_hint("for example: import \"lib.xn\""));
            }
        };
        self.end_stmt()?;
        // Xuan's standard library is built in; an import of a name without a
        // `.xn` path (e.g. `import "json"`) is a no-op hint, not a file.
        let path = if path.ends_with(".bsn") || path.ends_with(".xn") {
            path
        } else {
            String::new()
        };
        Ok(ImportDecl { path, span })
    }

    /// `构 Name { A, B(int) }` is a natural slip for an enum declaration.
    /// Struct fields always start `name:`, so a leading identifier without a
    /// following colon means the body is an enum variant list.
    fn struct_is_enum(&self) -> bool {
        matches!(self.peek_n(1), Tok::Ident(_))
            && matches!(self.peek_n(2), Tok::Punct(Punct::LBrace))
            && matches!(self.peek_n(3), Tok::Ident(_))
            && !matches!(self.peek_n(4), Tok::Punct(Punct::Colon))
    }

    fn parse_struct(&mut self) -> Result<StructDecl, Diag> {
        let span = self.span();
        self.bump(); // struct
        let (name, _) = self.expect_ident()?;
        let type_params = self.parse_type_names()?;
        self.expect(Punct::LBrace)?;
        let mut fields = Vec::new();
        let mut methods = Vec::new();
        while !self.at(Punct::RBrace) {
            if self.eat(Punct::Comma) || self.eat(Punct::Semi) {
                continue;
            }
            if self.at_kw(Keyword::Fn) {
                methods.push(self.parse_method(&name)?);
            } else if matches!(self.peek(), Tok::Ident(_))
                && matches!(self.peek_n(1), Tok::Punct(Punct::LParen))
            {
                // `add(self, n: int) { ... }` inside a struct is a method even
                // without the `fn` keyword.
                methods.push(self.parse_bare_method(&name)?);
            } else {
                let (fname, fspan) = self.expect_ident()?;
                self.expect(Punct::Colon)?;
                let ty = self.parse_type()?;
                fields.push(Field {
                    name: fname,
                    ty,
                    span: fspan,
                });
            }
            self.eat(Punct::Comma);
            self.eat(Punct::Semi);
        }
        self.expect(Punct::RBrace)?;
        Ok(StructDecl {
            name,
            type_params,
            fields,
            methods,
            span,
        })
    }

    /// Parse `fn name(self, arg: T) -> R { ... }` inside a struct or enum.
    /// The receiver is written as a bare `self`.
    fn parse_method(&mut self, owner: &str) -> Result<FnDecl, Diag> {
        let span = self.span();
        self.bump(); // fn
        self.parse_method_rest(owner, span)
    }

    fn parse_bare_method(&mut self, owner: &str) -> Result<FnDecl, Diag> {
        let span = self.span();
        self.parse_method_rest(owner, span)
    }

    fn parse_method_rest(&mut self, owner: &str, span: Span) -> Result<FnDecl, Diag> {
        let (name, _) = self.expect_ident()?;
        self.expect(Punct::LParen)?;
        let mut params = Vec::new();
        if self.at(Punct::RParen) {
            return Err(Diag::new(
                self.span(),
                "a method must start with `self`",
            ));
        }
        let receiver_alias;
        match self.peek() {
            Tok::Ident(first) if first == "self" || first == "自身" || first == "己" || first == "本" => {
                let (recv, pspan) = self.expect_ident()?;
                receiver_alias = recv;
                if self.at(Punct::Colon) {
                    return Err(Diag::new(self.span(), "`self` takes no type annotation"));
                }
                params.push(Param {
                    name: "self".to_string(),
                    ty: Type::Named(owner.to_string()),
                    span: pspan,
                });
            }
            other => {
                return Err(Diag::new(
                    self.span(),
                    format!(
                        "a method must start with `self`, found {}",
                        other.describe()
                    ),
                ));
            }
        }
        while self.eat(Punct::Comma) {
            if self.at(Punct::RParen) {
                break;
            }
            let (pname, pspan) = self.expect_ident()?;
            self.expect(Punct::Colon)?;
            let ty = self.parse_type()?;
            params.push(Param {
                name: pname,
                ty,
                span: pspan,
            });
        }
        self.expect(Punct::RParen)?;
        let ret = if self.eat(Punct::Arrow) {
            self.parse_type()?
        } else {
            Type::Unit
        };
        let (requires, ensures) = self.parse_contracts()?;
        let mut body = self.parse_block()?;
        if receiver_alias != "self" {
            body = crate::codegen::subst_body(&body, &receiver_alias, "self");
        }
        // The last expression of a value-returning method is its result.
        if !matches!(ret, Type::Unit) {
            if let Some(last) = body.pop() {
                match last.kind {
                    StmtKind::ExprStmt(value) => body.push(Stmt {
                        kind: StmtKind::Return(Some(value)),
                        span: last.span,
                    }),
                    kind => body.push(Stmt {
                        kind,
                        span: last.span,
                    }),
                }
            }
        }
        Ok(FnDecl {
            name,
            type_params: Vec::new(),
            params,
            ret,
            requires,
            ensures,
            body,
            span,
        })
    }

    fn parse_contracts(&mut self) -> Result<(Vec<Expr>, Vec<Expr>), Diag> {
        let mut requires = Vec::new();
        let mut ensures = Vec::new();
        loop {
            match self.peek() {
                Tok::Ident(s) if s == "requires" => {
                    self.bump();
                    requires.push(self.parse_expr()?);
                    let _ = self.eat(Punct::Semi) || self.eat(Punct::Comma);
                }
                Tok::Ident(s) if s == "ensures" => {
                    self.bump();
                    ensures.push(self.parse_expr()?);
                    let _ = self.eat(Punct::Semi) || self.eat(Punct::Comma);
                }
                _ => break,
            }
        }
        Ok((requires, ensures))
    }

    fn parse_fn(&mut self) -> Result<FnDecl, Diag> {
        let span = self.span();
        if !self.at_kw(Keyword::Fn) {
            return Err(Diag::new(
                span,
                format!(
                    "expected a top-level function (`fn`), found {}",
                    self.peek().describe()
                ),
            ));
        }
        self.bump();
        let (mut name, _) = self.expect_ident()?;
        if name == "主" || name == "入口" {
            name = "main".to_string();
        }
        let type_params = self.parse_type_params()?;
        self.expect(Punct::LParen)?;
        let params = self.parse_params()?;
        self.expect(Punct::RParen)?;
        let ret = if self.eat(Punct::Arrow) {
            self.parse_type()?
        } else if matches!(self.peek(), Tok::Ident(s) if s != "requires" && s != "ensures")
            || matches!(
                self.peek(),
                Tok::Kw(
                    Keyword::TypeInt
                        | Keyword::TypeBool
                        | Keyword::TypeString
                        | Keyword::TypeFloat
                )
            )
            || self.at(Punct::LBracket)
            || (self.at(Punct::LParen) && matches!(self.peek_n(1), Tok::Punct(Punct::RParen)))
        {
            // Forgiving form: a return type may omit `->` (`函 f() 整 { ... }`).
            self.parse_type()?
        } else {
            Type::Unit
        };
        let (requires, ensures) = self.parse_contracts()?;
        let mut body = self.parse_block()?;
        // The last expression of a value-returning function is its result:
        // `函 f() -> 整 { 1 }` is `return 1;`. Unit functions ignore it.
        if !matches!(ret, Type::Unit) {
            if let Some(last) = body.pop() {
                match last.kind {
                    StmtKind::ExprStmt(value) => body.push(Stmt {
                        kind: StmtKind::Return(Some(value)),
                        span: last.span,
                    }),
                    kind => body.push(Stmt {
                        kind,
                        span: last.span,
                    }),
                }
            }
        }
        Ok(FnDecl {
            name,
            type_params,
            params,
            ret,
            requires,
            ensures,
            body,
            span,
        })
    }

    fn at_leading_type(&self) -> bool {
        matches!(
            self.peek(),
            Tok::Kw(
                Keyword::TypeInt
                    | Keyword::TypeBool
                    | Keyword::TypeString
                    | Keyword::TypeFloat
            ) | Tok::Punct(Punct::LBracket)
                | Tok::Punct(Punct::LBrace)
        ) || matches!(self.peek(), Tok::Ident(name) if name == "结果" || name == "Result" || name == "Option")
    }

    /// `结果[整] parse(s: 串) { ... }` puts the return type first.
    fn parse_typed_fn(&mut self) -> Result<FnDecl, Diag> {
        let span = self.span();
        let ret = self.parse_type()?;
        let (mut name, _) = self.expect_ident()?;
        if name == "主" || name == "入口" {
            name = "main".to_string();
        }
        let type_params = self.parse_type_params()?;
        self.expect(Punct::LParen)?;
        let params = self.parse_params()?;
        self.expect(Punct::RParen)?;
        let ret = if self.eat(Punct::Arrow) {
            self.parse_type()?
        } else {
            ret
        };
        let (requires, ensures) = self.parse_contracts()?;
        let mut body = self.parse_block()?;
        if !matches!(ret, Type::Unit) {
            if let Some(last) = body.pop() {
                match last.kind {
                    StmtKind::ExprStmt(value) => body.push(Stmt {
                        kind: StmtKind::Return(Some(value)),
                        span: last.span,
                    }),
                    kind => body.push(Stmt {
                        kind,
                        span: last.span,
                    }),
                }
            }
        }
        Ok(FnDecl {
            name,
            type_params,
            params,
            ret,
            requires,
            ensures,
            body,
            span,
        })
    }

    fn parse_typed_empty_list(&mut self) -> Option<(Type, Expr)> {
        if !self.at(Punct::LBracket) {
            return None;
        }
        let save = self.pos;
        let span = self.span();
        let parsed = (|| -> Result<(Type, Expr), Diag> {
            let ty = self.parse_type()?;
            // `[整]()` is the canonical typed empty list; `[整]` is accepted
            // too, because a type keyword cannot be a list element expression.
            if self.eat(Punct::LParen) {
                self.expect(Punct::RParen)?;
            }
            Ok((ty, self.new_expr(ExprKind::List(Vec::new()), span)))
        })();
        match parsed {
            Ok(value) => Some(value),
            Err(_) => {
                self.pos = save;
                None
            }
        }
    }

    fn parse_type(&mut self) -> Result<Type, Diag> {
        // `()` is the unit type, as in Rust.
        if self.at(Punct::LParen) && matches!(self.peek_n(1), Tok::Punct(Punct::RParen)) {
            self.bump();
            self.bump();
            return Ok(Type::Unit);
        }
        if self.eat(Punct::LBracket) {
            let inner = self.parse_type()?;
            self.expect(Punct::RBracket)?;
            return Ok(Type::List(Box::new(inner)));
        }
        // `fn(int, string) -> bool` is a function value type.
        if self.at_kw(Keyword::Fn) {
            self.bump();
            self.expect(Punct::LParen)?;
            let mut params = Vec::new();
            if !self.at(Punct::RParen) {
                loop {
                    params.push(self.parse_type()?);
                    if !self.eat(Punct::Comma) {
                        break;
                    }
                    if self.at(Punct::RParen) {
                        break;
                    }
                }
            }
            self.expect(Punct::RParen)?;
            let ret = if self.eat(Punct::Arrow) {
                self.parse_type()?
            } else {
                Type::Unit
            };
            return Ok(Type::Fn(params, Box::new(ret)));
        }
        // `{string: int}` is a map type; the literal uses the same shape.
        if self.eat(Punct::LBrace) {
            let key = self.parse_type()?;
            self.expect(Punct::Colon)?;
            let value = self.parse_type()?;
            self.expect(Punct::RBrace)?;
            return Ok(Type::Map(Box::new(key), Box::new(value)));
        }
        let ty = match self.peek() {
            Tok::Kw(Keyword::TypeInt) => Type::Int,
            Tok::Kw(Keyword::TypeBool) => Type::Bool,
            Tok::Kw(Keyword::TypeString) => Type::Str,
            Tok::Kw(Keyword::TypeFloat) => Type::Float,
            // A model sometimes writes `x: 真` for a bool annotation.
            Tok::Kw(Keyword::True) | Tok::Kw(Keyword::False) => Type::Bool,
            Tok::Ident(name) => match name.as_str() {
                "空" | "空类型" | "无返回" | "unit" => Type::Unit,
                "整数" => Type::Int,
                "布尔" | "真假" | "真" | "假" => Type::Bool,
                "字符串" => Type::Str,
                "浮点" | "小数" | "浮点数" => Type::Float,
                "Json" | "json" | "JSON" => Type::Json,
                "Result" | "result" | "结果"
                    if matches!(self.peek_n(1), Tok::Punct(Punct::LBracket)) =>
                {
                    self.bump(); // Result
                    self.expect(Punct::LBracket)?;
                    let inner = self.parse_type()?;
                    self.expect(Punct::RBracket)?;
                    return Ok(Type::Result(Box::new(inner)));
                }
                // Accept the Rust-style `Result<int>` as an alias.
                "Result" | "result" | "结果"
                    if matches!(self.peek_n(1), Tok::Punct(Punct::Lt)) =>
                {
                    self.bump(); // Result
                    let args = self.parse_type_args()?;
                    let inner = args
                        .into_iter()
                        .next()
                        .unwrap_or(Type::Unit);
                    return Ok(Type::Result(Box::new(inner)));
                }
                _ if matches!(self.peek_n(1), Tok::Punct(Punct::Lt)) => {
                    self.bump(); // name
                    let args = self.parse_type_args()?;
                    return Ok(Type::Generic(name.clone(), args));
                }
                _ => Type::Named(name.clone()),
            },
            other => {
                return Err(Diag::new(
                    self.span(),
                    format!("expected a type, found {}", other.describe()),
                )
                .with_hint(
                    "types are int, float, bool, string, [int], {string: int}, Result[int] or a struct name",
                ));
            }
        };
        self.bump();
        Ok(ty)
    }

    fn parse_block(&mut self) -> Result<Vec<Stmt>, Diag> {
        self.expect(Punct::LBrace)?;
        let mut stmts = Vec::new();
        loop {
            if self.eat(Punct::Semi) {
                continue;
            }
            if self.eat(Punct::RBrace) {
                break;
            }
            if matches!(self.peek(), Tok::Eof) {
                return Err(Diag::new(self.span(), "unclosed block: expected `}`"));
            }
            // Recovery: a stray `else { ... }` inside a block is treated as
            // an unconditional block. Models sometimes write
            // `若 c { 否则 { x } }` when they mean `若 c { x }`.
            if self.at_kw(Keyword::Else) {
                self.bump();
                let body = self.parse_block()?;
                stmts.extend(body);
                continue;
            }
            stmts.push(self.parse_stmt()?);
        }
        Ok(stmts)
    }

    fn parse_stmt(&mut self) -> Result<Stmt, Diag> {
        let span = self.span();
        match self.peek() {
            Tok::Kw(Keyword::Let) => {
                self.bump();
                // `设` already lexes as `let mut`; a follow-up `mut`/`变`
                // (e.g. `设 mut x = 1`) is redundant but harmless.
                let mut mutable = false;
                while self.at_kw(Keyword::Mut) {
                    self.bump();
                    mutable = true;
                }
                let (name, _) = self.expect_ident()?;
                let mut ty = if self.eat(Punct::Colon) {
                    Some(self.parse_type()?)
                } else {
                    None
                };
                self.expect(Punct::Eq)?;
                let init = if let Some((list_ty, empty)) = self.parse_typed_empty_list() {
                    if ty.is_none() {
                        ty = Some(list_ty);
                    }
                    empty
                } else {
                    self.parse_expr()?
                };
                self.end_stmt()?;
                Ok(Stmt {
                    kind: StmtKind::Let {
                        name,
                        mutable,
                        ty,
                        init,
                    },
                    span,
                })
            }
            Tok::Kw(Keyword::If) => self.parse_if(),
            Tok::Ident(name)
                if name == "合"
                    && !matches!(self.peek_n(1), Tok::Punct(Punct::LParen)) =>
            {
                // `合 e { ... }` is a natural spelling of `match e { ... }`.
                // `合(xs, "-")` stays the join builtin.
                self.bump();
                self.parse_match_body(span)
            }
            Tok::Ident(name) if name == "环" => {
                self.bump();
                let (var, _) = self.expect_ident()?;
                if matches!(self.peek(), Tok::Ident(w) if w == "自" || w == "从") {
                    self.bump();
                }
                let start = self.parse_expr()?;
                if matches!(self.peek(), Tok::Ident(w) if w == "至" || w == "到") {
                    self.bump();
                } else {
                    return Err(Diag::new(
                        self.span(),
                        "expected `至` in `环 i 自 0 至 n { ... }`",
                    ));
                }
                let end = self.parse_expr()?;
                let body = self.parse_block()?;
                Ok(Stmt {
                    kind: StmtKind::For {
                        var,
                        start,
                        end,
                        inclusive: false,
                        body,
                    },
                    span,
                })
            }
            Tok::Kw(Keyword::Match) => self.parse_match(),
            Tok::Kw(Keyword::While) => {
                self.bump();
                let cond = self.parse_condition()?;
                let cond = self.condition_expr(cond);
                let body = self.parse_block()?;
                Ok(Stmt {
                    kind: StmtKind::While { cond, body },
                    span,
                })
            }
            Tok::Kw(Keyword::For) => {
                self.bump();
                let (var, _) = self.expect_ident()?;
                let var2 = if self.eat(Punct::Comma) {
                    Some(self.expect_ident()?.0)
                } else {
                    None
                };
                if self.at_kw(Keyword::In) {
                    self.bump();
                    let first = self.parse_expr()?;
                    if self.at(Punct::DotDot) || self.at(Punct::DotDotEq) {
                        let inclusive = self.eat(Punct::DotDotEq);
                        if !inclusive {
                            self.expect(Punct::DotDot)?;
                        }
                        let end = self.parse_expr()?;
                        let body = self.parse_block()?;
                        Ok(Stmt {
                            kind: StmtKind::For {
                                var,
                                start: first,
                                end,
                                inclusive,
                                body,
                            },
                            span,
                        })
                    } else {
                        let body = self.parse_block()?;
                        Ok(Stmt {
                            kind: StmtKind::ForEach {
                                var,
                                var2,
                                iterable: first,
                                body,
                            },
                            span,
                        })
                    }
                } else if matches!(self.peek(), Tok::Ident(w) if w == "从" || w == "自") {
                    self.bump();
                    let start = self.parse_expr()?;
                    if !matches!(self.peek(), Tok::Ident(w) if w == "到" || w == "至") {
                        return Err(Diag::new(
                            self.span(),
                            "expected `到` in `逐 i 从 0 到 n { ... }`",
                        ));
                    }
                    self.bump();
                    let end = self.parse_expr()?;
                    let body = self.parse_block()?;
                    Ok(Stmt {
                        kind: StmtKind::For {
                            var,
                            start,
                            end,
                            inclusive: false,
                            body,
                        },
                        span,
                    })
                } else {
                    Err(Diag::new(
                        self.span(),
                        format!("expected `in`, found {}", self.peek().describe()),
                    ))
                }
            }
            Tok::Kw(Keyword::Return) => {
                self.bump();
                let value = if self.at(Punct::Semi)
                    || self.at(Punct::RBrace)
                    || matches!(self.peek(), Tok::Eof)
                {
                    None
                } else {
                    Some(self.parse_expr()?)
                };
                self.end_stmt()?;
                Ok(Stmt {
                    kind: StmtKind::Return(value),
                    span,
                })
            }
            Tok::Kw(Keyword::Break) => {
                self.bump();
                self.end_stmt()?;
                Ok(Stmt {
                    kind: StmtKind::Break,
                    span,
                })
            }
            Tok::Kw(Keyword::Continue) => {
                self.bump();
                self.end_stmt()?;
                Ok(Stmt {
                    kind: StmtKind::Continue,
                    span,
                })
            }
            Tok::Kw(Keyword::Print) => {
                self.bump();
                // `印 x;` and `印(x);` are both accepted. The expression
                // parser already handles the parenthesized primary form.
                let value = self.parse_expr()?;
                self.end_stmt()?;
                Ok(Stmt {
                    kind: StmtKind::Print(value),
                    span,
                })
            }
            _ => {
                let expr = self.parse_expr()?;
                // Assignment is a statement, not an expression. Accept `x = e`,
                // `p.x = e` and `xs[i] = e`; the checker validates the target.
                if self.at(Punct::Eq) {
                    if !matches!(
                        expr.kind,
                        ExprKind::Var(_) | ExprKind::Field(_, _) | ExprKind::Index(_, _)
                    ) {
                        return Err(Diag::new(
                            span,
                            "the left side of `=` must be a variable, field or element",
                        ));
                    }
                    self.bump();
                    let value = self.parse_expr()?;
                    self.end_stmt()?;
                    Ok(Stmt {
                        kind: StmtKind::Set {
                            target: expr,
                            value,
                        },
                        span,
                    })
                } else {
                    self.end_stmt()?;
                    Ok(Stmt {
                        kind: StmtKind::ExprStmt(expr),
                        span,
                    })
                }
            }
        }
    }

    fn parse_if(&mut self) -> Result<Stmt, Diag> {
        let span = self.span();
        self.bump(); // if
        let cond = self.parse_condition()?;
        let cond = self.condition_expr(cond);
        let then_body = self.parse_block()?;
        // `否则` is the Chinese else. Accept legacy `否 { ... }` / `否 若 ...`
        // too: `否` is the false literal, but a bare block cannot follow an
        // expression statement, so this is unambiguous.
        let legacy_else = self.at_kw(Keyword::False)
            && matches!(self.peek_n(1), Tok::Punct(Punct::LBrace) | Tok::Kw(Keyword::If));
        let else_body = if self.at_kw(Keyword::Else) || legacy_else {
            self.bump();
            if self.at_kw(Keyword::If) {
                Some(ElseBranch::ElseIf(Box::new(self.parse_if()?)))
            } else {
                Some(ElseBranch::Else(self.parse_block()?))
            }
        } else {
            None
        };
        Ok(Stmt {
            kind: StmtKind::If {
                cond,
                then_body,
                else_body,
            },
            span,
        })
    }

    fn parse_match(&mut self) -> Result<Stmt, Diag> {
        let span = self.span();
        self.bump(); // match
        self.parse_match_body(span)
    }

    fn parse_match_body(&mut self, span: Span) -> Result<Stmt, Diag> {
        let scrutinee = self.parse_expr()?;
        self.expect(Punct::LBrace)?;
        let mut arms = Vec::new();
        while !self.at(Punct::RBrace) {
            if self.eat(Punct::Semi) {
                continue;
            }
            let arm_span = self.span();
            let pattern = self.parse_pattern()?;
            let arrow = if self.eat(Punct::FatArrow) {
                true
            } else if self.eat(Punct::Arrow) {
                true
            } else {
                false
            };
            let body = if self.at(Punct::LBrace) {
                self.parse_block()?
            } else if !arrow
                || matches!(
                    self.peek(),
                    Tok::Kw(
                        Keyword::Return
                            | Keyword::Print
                            | Keyword::Break
                            | Keyword::Continue
                    )
                )
            {
                // `pattern return expr` / `pattern -> return expr` is accepted.
                vec![self.parse_stmt()?]
            } else {
                let expr = self.parse_expr()?;
                vec![Stmt {
                    kind: StmtKind::ExprStmt(expr),
                    span: arm_span,
                }]
            };
            arms.push(MatchArm {
                pattern,
                body,
                span: arm_span,
            });
            self.eat(Punct::Comma);
            self.eat(Punct::Semi);
        }
        self.expect(Punct::RBrace)?;
        Ok(Stmt {
            kind: StmtKind::Match { scrutinee, arms },
            span,
        })
    }

    fn parse_pattern(&mut self) -> Result<Pattern, Diag> {
        if matches!(self.peek(), Tok::Ident(name) if name == "_") {
            self.bump();
            return Ok(Pattern::Wildcard);
        }
        let (first, _) = self.expect_ident()?;
        let (enum_name, variant) = if self.eat(Punct::ColonColon) || self.eat(Punct::Dot) {
            let (variant, _) = self.expect_ident()?;
            (Some(first), variant)
        } else {
            (None, first)
        };
        let mut binds = Vec::new();
        if self.eat(Punct::LParen) {
            if !self.at(Punct::RParen) {
                loop {
                    let (bind, _) = self.expect_ident()?;
                    binds.push(bind);
                    if !self.eat(Punct::Comma) {
                        break;
                    }
                    if self.at(Punct::RParen) {
                        break;
                    }
                }
            }
            self.expect(Punct::RParen)?;
        }
        Ok(Pattern::Variant {
            enum_name,
            variant,
            binds,
        })
    }

    fn parse_expr(&mut self) -> Result<Expr, Diag> {
        self.parse_binary(0)
    }

    /// Conditions may use `=` for equality (`若 n%15 = 0`); assignment is not
    /// valid there, so this is unambiguous and saves a repair turn.
    fn parse_condition(&mut self) -> Result<Expr, Diag> {
        let mut cond = self.parse_expr()?;
        if self.at(Punct::Eq) {
            let span = self.span();
            self.bump();
            let rhs = self.parse_expr()?;
            cond = self.new_expr(
                ExprKind::Binary(BinOp::Eq, Box::new(cond), Box::new(rhs)),
                span,
            );
        }
        Ok(cond)
    }

    /// `if r? { ... }` means "if r is ok". A propagate in condition position is
    /// not a useful bool, so rewrite it to `is_ok(r)`.
    fn condition_expr(&mut self, cond: Expr) -> Expr {
        let span = cond.span;
        match cond.kind {
            ExprKind::Propagate(inner) => {
                self.new_expr(ExprKind::Call("is_ok".to_string(), vec![*inner]), span)
            }
            _ => cond,
        }
    }

    fn parse_binary(&mut self, min_bp: u8) -> Result<Expr, Diag> {
        let mut lhs = self.parse_unary()?;
        loop {
            let (l_bp, op) = match self.peek() {
                Tok::Punct(Punct::OrOr) => (1, BinOp::Or),
                Tok::Punct(Punct::AndAnd) => (3, BinOp::And),
                Tok::Punct(Punct::EqEq) => (5, BinOp::Eq),
                Tok::Punct(Punct::NotEq) => (5, BinOp::Ne),
                Tok::Punct(Punct::Lt) => (7, BinOp::Lt),
                Tok::Punct(Punct::LtEq) => (7, BinOp::Le),
                Tok::Punct(Punct::Gt) => (7, BinOp::Gt),
                Tok::Punct(Punct::GtEq) => (7, BinOp::Ge),
                Tok::Punct(Punct::Plus) => (9, BinOp::Add),
                Tok::Punct(Punct::Minus) => (9, BinOp::Sub),
                Tok::Punct(Punct::Star) => (11, BinOp::Mul),
                Tok::Punct(Punct::Slash) => (11, BinOp::Div),
                Tok::Punct(Punct::Percent) => (11, BinOp::Rem),
                _ => break,
            };
            if l_bp < min_bp {
                break;
            }
            let lhs_span = self.span();
            self.bump();
            let rhs = self.parse_binary(l_bp + 1)?;
            lhs = self.new_expr(ExprKind::Binary(op, Box::new(lhs), Box::new(rhs)), lhs_span);
        }
        Ok(lhs)
    }

    fn parse_unary(&mut self) -> Result<Expr, Diag> {
        let span = self.span();
        if self.at(Punct::Bang) {
            self.bump();
            let inner = self.parse_unary()?;
            return Ok(self.new_expr(ExprKind::Unary(UnOp::Not, Box::new(inner)), span));
        }
        // Natural Chinese `否 expr` means logical not. A bare `否` is still the
        // false literal; only treat it as a prefix operator when an expression
        // clearly follows.
        if self.at_kw(Keyword::False) && starts_expression(self.peek_n(1)) {
            self.bump();
            let inner = self.parse_unary()?;
            return Ok(self.new_expr(ExprKind::Unary(UnOp::Not, Box::new(inner)), span));
        }
        if self.at(Punct::Minus) {
            self.bump();
            let inner = self.parse_unary()?;
            return Ok(self.new_expr(ExprKind::Unary(UnOp::Neg, Box::new(inner)), span));
        }
        self.parse_postfix()
    }

    fn parse_postfix(&mut self) -> Result<Expr, Diag> {
        let span = self.span();
        let mut expr = self.parse_primary()?;
        loop {
            if self.eat(Punct::LBracket) {
                let first = self.parse_expr()?;
                if self.at(Punct::DotDot) || self.at(Punct::DotDotEq) {
                    let inclusive = self.eat(Punct::DotDotEq);
                    if !inclusive {
                        self.expect(Punct::DotDot)?;
                    }
                    let end = self.parse_expr()?;
                    self.expect(Punct::RBracket)?;
                    expr = self.new_expr(
                        ExprKind::Slice {
                            object: Box::new(expr),
                            start: Box::new(first),
                            end: Box::new(end),
                            inclusive,
                        },
                        span,
                    );
                } else {
                    self.expect(Punct::RBracket)?;
                    expr = self.new_expr(ExprKind::Index(Box::new(expr), Box::new(first)), span);
                }
            } else if self.eat(Punct::Dot) {
                let (field, _) = self.expect_ident()?;
                if self.eat(Punct::LParen) {
                    // Rust-style method call: `xs.len()`, `xs.push(4)`,
                    // `s.trim()`. It is `len(xs)` etc. under the hood.
                    let mut args = vec![expr];
                    if !self.at(Punct::RParen) {
                        loop {
                            args.push(self.parse_expr()?);
                            if !self.eat(Punct::Comma) {
                                break;
                            }
                            if self.at(Punct::RParen) {
                                break;
                            }
                        }
                    }
                    self.expect(Punct::RParen)?;
                    expr = self.new_expr(ExprKind::Call(field, args), span);
                } else {
                    expr = self.new_expr(ExprKind::Field(Box::new(expr), field), span);
                }
            } else if self.eat(Punct::Question) {
                expr = self.new_expr(ExprKind::Propagate(Box::new(expr)), span);
            } else {
                break;
            }
        }
        Ok(expr)
    }

    fn parse_primary(&mut self) -> Result<Expr, Diag> {
        let span = self.span();
        match self.peek().clone() {
            Tok::Int(n) => {
                self.bump();
                Ok(self.new_expr(ExprKind::Int(n), span))
            }
            Tok::Float(n) => {
                self.bump();
                Ok(self.new_expr(ExprKind::Float(n), span))
            }
            Tok::Str(s) => {
                self.bump();
                self.string_expr(s, span)
            }
            Tok::Kw(Keyword::True) => {
                self.bump();
                Ok(self.new_expr(ExprKind::Bool(true), span))
            }
            Tok::Kw(Keyword::False) => {
                self.bump();
                Ok(self.new_expr(ExprKind::Bool(false), span))
            }
            Tok::Kw(Keyword::Fn) => self.parse_closure(),
            // Forgiving struct literal: `构 P { x: 1 }` is accepted alongside
            // `P { x: 1 }` because the declaration keyword is also a natural
            // constructor marker in Chinese.
            Tok::Kw(Keyword::Struct) => {
                self.bump();
                let (name, _) = self.expect_ident()?;
                let type_args = if self.at(Punct::Lt) {
                    self.parse_type_args()?
                } else {
                    Vec::new()
                };
                if !self.at(Punct::LBrace) {
                    return Err(Diag::new(span, "expected `{` after a struct literal name"));
                }
                self.parse_struct_literal(name, type_args, span)
            }
            Tok::Ident(name) => {
                self.bump();
                if self.at(Punct::ColonColon) {
                    self.bump();
                    if self.at(Punct::Lt) {
                        let type_args = self.parse_type_args()?;
                        if self.eat(Punct::ColonColon) {
                            let (variant, _) = self.expect_ident()?;
                            let args = self.parse_enum_args()?;
                            Ok(self.new_expr(
                                ExprKind::EnumLit {
                                    enum_name: name,
                                    type_args,
                                    variant,
                                    args,
                                },
                                span,
                            ))
                        } else if self.at(Punct::LBrace) && self.looks_like_struct_literal() {
                            self.parse_struct_literal(name, type_args, span)
                        } else {
                            Err(Diag::new(
                                span,
                                "expected `::variant` or a struct literal after type arguments",
                            ))
                        }
                    } else {
                        let (variant, _) = self.expect_ident()?;
                        let args = self.parse_enum_args()?;
                        Ok(self.new_expr(
                            ExprKind::EnumLit {
                                enum_name: name,
                                type_args: Vec::new(),
                                variant,
                                args,
                            },
                            span,
                        ))
                    }
                } else if self.eat(Punct::LParen) {
                    let mut args = Vec::new();
                    if !self.at(Punct::RParen) {
                        loop {
                            args.push(self.parse_expr()?);
                            if !self.eat(Punct::Comma) {
                                break;
                            }
                            if self.at(Punct::RParen) {
                                break;
                            }
                        }
                    }
                    self.expect(Punct::RParen)?;
                    // Builtin aliases are resolved by the checker, where user
                    // functions are known and shadow builtins globally.
                    Ok(self.new_expr(ExprKind::Call(name, args), span))
                } else if self.at(Punct::LBrace) && self.looks_like_struct_literal() {
                    self.parse_struct_literal(name, Vec::new(), span)
                } else {
                    Ok(self.new_expr(ExprKind::Var(name), span))
                }
            }
            Tok::Punct(Punct::LParen) => {
                self.bump();
                let inner = self.parse_expr()?;
                self.expect(Punct::RParen)?;
                Ok(inner)
            }
            Tok::Punct(Punct::LBracket) => {
                self.bump();
                let mut items = Vec::new();
                if !self.at(Punct::RBracket) {
                    loop {
                        items.push(self.parse_expr()?);
                        if !self.eat(Punct::Comma) {
                            break;
                        }
                        if self.at(Punct::RBracket) {
                            break;
                        }
                    }
                }
                self.expect(Punct::RBracket)?;
                Ok(self.new_expr(ExprKind::List(items), span))
            }
            Tok::Punct(Punct::LBrace) => {
                // `{k: v, ...}` is a map literal. A `{` never starts a block
                // in expression position, so this is unambiguous.
                self.bump();
                let mut pairs = Vec::new();
                if !self.at(Punct::RBrace) {
                    loop {
                        let key = self.parse_expr()?;
                        self.expect(Punct::Colon)?;
                        let value = self.parse_expr()?;
                        pairs.push((key, value));
                        if !self.eat(Punct::Comma) {
                            break;
                        }
                        if self.at(Punct::RBrace) {
                            break;
                        }
                    }
                }
                self.expect(Punct::RBrace)?;
                Ok(self.new_expr(ExprKind::MapLit(pairs), span))
            }
            other => Err(Diag::new(
                span,
                format!("expected an expression, found {}", other.describe()),
            )),
        }
    }

    fn parse_closure(&mut self) -> Result<Expr, Diag> {
        let span = self.span();
        self.bump(); // fn
        self.expect(Punct::LParen)?;
        let mut params = Vec::new();
        if !self.at(Punct::RParen) {
            loop {
                let (name, _) = self.expect_ident()?;
                let ty = if self.eat(Punct::Colon) {
                    Some(self.parse_type()?)
                } else {
                    None
                };
                params.push((name, ty));
                if !self.eat(Punct::Comma) {
                    break;
                }
                if self.at(Punct::RParen) {
                    break;
                }
            }
        }
        self.expect(Punct::RParen)?;
        let ret = if self.eat(Punct::Arrow) {
            Some(self.parse_type()?)
        } else {
            None
        };
        let body = self.parse_block()?;
        Ok(self.new_expr(
            ExprKind::Closure {
                params,
                ret,
                body,
            },
            span,
        ))
    }

    /// Desugar `"hi {name}"` into `"hi " + to_string(name)`. Only variable and
    /// field paths are interpolated; `{{` and `}}` are literal braces.
    fn string_expr(&mut self, text: String, span: Span) -> Result<Expr, Diag> {
        if !text.contains('{') {
            return Ok(self.new_expr(ExprKind::Str(text), span));
        }
        let mut parts: Vec<Expr> = Vec::new();
        let mut literal = String::new();
        let mut chars = text.chars().peekable();
        while let Some(c) = chars.next() {
            match c {
                '{' if chars.peek() == Some(&'{') => {
                    chars.next();
                    literal.push('{');
                }
                '{' => {
                    let mut path = String::new();
                    let mut closed = false;
                    for inner in chars.by_ref() {
                        if inner == '}' {
                            closed = true;
                            break;
                        }
                        path.push(inner);
                    }
                    if !closed {
                        return Err(Diag::new(span, "unclosed `{` in an interpolated string"));
                    }
                    // `{}` is a literal brace pair (common in JSON strings),
                    // not an interpolation hole.
                    if path.is_empty() {
                        literal.push('{');
                        literal.push('}');
                        continue;
                    }
                    if !literal.is_empty() {
                        parts.push(
                            self.new_expr(ExprKind::Str(std::mem::take(&mut literal)), span),
                        );
                    }
                    let value = self.interpolation_expr(&path, span)?;
                    parts.push(self.new_expr(
                        ExprKind::Call("to_string".to_string(), vec![value]),
                        span,
                    ));
                }
                '}' if chars.peek() == Some(&'}') => {
                    chars.next();
                    literal.push('}');
                }
                other => literal.push(other),
            }
        }
        if !literal.is_empty() {
            parts.push(self.new_expr(ExprKind::Str(literal), span));
        }
        let mut iter = parts.into_iter();
        let Some(mut acc) = iter.next() else {
            return Ok(self.new_expr(ExprKind::Str(String::new()), span));
        };
        for rhs in iter {
            acc = self.new_expr(
                ExprKind::Binary(BinOp::Add, Box::new(acc), Box::new(rhs)),
                span,
            );
        }
        Ok(acc)
    }

    /// Parse the inside of `{...}` as a full expression. This lets models write
    /// `"{line_total(it)}"` or `"{a + b}"`, not only a variable path.
    fn parse_inner_expr(&mut self, path: &str, span: Span) -> Option<Expr> {
        let tokens = crate::lexer::lex_at(path, span.line).ok()?;
        let mut sub = Parser {
            toks: &tokens,
            pos: 0,
            next_expr_id: self.next_expr_id,
        };
        let expr = sub.parse_expr().ok()?;
        if !matches!(sub.peek(), Tok::Eof) {
            return None;
        }
        self.next_expr_id = sub.next_expr_id;
        Some(expr)
    }

    fn interpolation_expr(&mut self, path: &str, span: Span) -> Result<Expr, Diag> {
        let mut segments = path.split('.');
        let first = segments.next().unwrap_or("");
        if !is_ident_text(first) {
            if let Some(expr) = self.parse_inner_expr(path, span) {
                return Ok(expr);
            }
            // A JSON object written in a normal string (`"{\"a\":1}"`) is a
            // literal, not a bad interpolation hole. Raw backticks remain the
            // recommended form, but this keeps the common slip compiling.
            if path.contains('"') || path.contains(':') {
                return Ok(self.new_expr(ExprKind::Str(format!("{{{path}}}")), span));
            }
            return Err(Diag::new(span, format!("cannot interpolate `{{{path}}}`")).with_hint(
                "interpolation takes a variable or field path, like {name} or {user.name}",
            ));
        }
        let mut expr = self.new_expr(ExprKind::Var(first.to_string()), span);
        for segment in segments {
            if !is_ident_text(segment) {
                if let Some(expr) = self.parse_inner_expr(path, span) {
                    return Ok(expr);
                }
                if path.contains('"') || path.contains(':') {
                    return Ok(self.new_expr(ExprKind::Str(format!("{{{path}}}")), span));
                }
                return Err(Diag::new(span, format!("cannot interpolate `{{{path}}}`")).with_hint(
                    "interpolation takes a variable or field path, like {name} or {user.name}",
                ));
            }
            expr = self.new_expr(ExprKind::Field(Box::new(expr), segment.to_string()), span);
        }
        Ok(expr)
    }

    /// A `{` after an identifier is a struct literal only when it starts with
    /// `field:`. Otherwise it is the block of an `if`/`while`/`for` whose
    /// condition ends at the identifier.
    fn looks_like_struct_literal(&self) -> bool {
        matches!(self.peek_n(1), Tok::Ident(_))
            && matches!(self.peek_n(2), Tok::Punct(Punct::Colon))
    }

    fn parse_enum_args(&mut self) -> Result<Vec<Expr>, Diag> {
        let mut args = Vec::new();
        if self.eat(Punct::LParen) {
            if !self.at(Punct::RParen) {
                loop {
                    args.push(self.parse_expr()?);
                    if !self.eat(Punct::Comma) {
                        break;
                    }
                    if self.at(Punct::RParen) {
                        break;
                    }
                }
            }
            self.expect(Punct::RParen)?;
        }
        Ok(args)
    }

    fn parse_struct_literal(
        &mut self,
        name: String,
        type_args: Vec<Type>,
        span: Span,
    ) -> Result<Expr, Diag> {
        self.expect(Punct::LBrace)?;
        let mut fields = Vec::new();
        loop {
            let (field, _) = self.expect_ident()?;
            self.expect(Punct::Colon)?;
            let value = self.parse_expr()?;
            fields.push((field, value));
            if self.at(Punct::RBrace) {
                break;
            }
            // Commas are optional between struct-literal fields: a newline or
            // just the next `name:` is enough. A trailing comma is also fine.
            self.eat(Punct::Comma);
            if self.at(Punct::RBrace) {
                break;
            }
        }
        self.expect(Punct::RBrace)?;
        Ok(self.new_expr(
            ExprKind::StructLit {
                name,
                type_args,
                fields,
            },
            span,
        ))
    }
}

/// Whether a token can begin an expression. Used to distinguish `否 x` (not x)
/// from the bare `否` false literal.
fn starts_expression(tok: &Tok) -> bool {
    matches!(
        tok,
        Tok::Ident(_)
            | Tok::Int(_)
            | Tok::Float(_)
            | Tok::Str(_)
            | Tok::Punct(Punct::LParen)
            | Tok::Punct(Punct::LBracket)
            | Tok::Punct(Punct::LBrace)
            | Tok::Punct(Punct::Bang)
            | Tok::Punct(Punct::Minus)
            | Tok::Kw(Keyword::True)
            | Tok::Kw(Keyword::False)
            | Tok::Kw(Keyword::Fn)
    )
}

/// A token that clearly begins a new statement, used for semicolon-free,
/// single-line programs.
fn starts_statement(tok: &Tok) -> bool {
    matches!(
        tok,
        Tok::Ident(_)
            | Tok::Kw(Keyword::Let)
            | Tok::Kw(Keyword::If)
            | Tok::Kw(Keyword::While)
            | Tok::Kw(Keyword::For)
            | Tok::Kw(Keyword::Return)
            | Tok::Kw(Keyword::Print)
            | Tok::Kw(Keyword::Break)
            | Tok::Kw(Keyword::Continue)
            | Tok::Kw(Keyword::Match)
            | Tok::Kw(Keyword::Struct)
            | Tok::Kw(Keyword::Enum)
            | Tok::Kw(Keyword::Import)
            | Tok::Kw(Keyword::Extern)
    )
}
