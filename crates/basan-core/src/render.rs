use crate::ast::*;
use crate::check::Checked;
use crate::lang::{Keyword, Variant};
use std::collections::HashSet;

/// Render a checked module as canonical Xuan source using a given variant's
/// keywords. This is the bridge that lets one program be presented in English,
/// Chinese or hybrid form without touching the compiler pipeline.
pub fn render_module(checked: &Checked, variant: &Variant) -> String {
    render_source(&checked.module, variant)
}

/// Render a single expression in canonical English syntax (used in diagnostics
/// and verification obligation labels).
pub fn render_expr_en(expr: &Expr) -> String {
    let empty = HashSet::new();
    let renderer = Renderer {
        variant: &crate::lang::EN,
        user_fns: &empty,
    };
    renderer.expr(expr)
}

/// Render a parsed file or project without type information. Used by
/// `xuan fmt`, which should format even a file that only imports.
pub fn render_source(module: &Module, variant: &Variant) -> String {
    let names: HashSet<String> = module
        .fns
        .iter()
        .map(|f| f.name.clone())
        .chain(module.externs.iter().map(|e| e.name.clone()))
        .chain(
            module
                .structs
                .iter()
                .flat_map(|s| s.methods.iter().map(|m| m.name.clone())),
        )
        .chain(
            module
                .enums
                .iter()
                .flat_map(|e| e.methods.iter().map(|m| m.name.clone())),
        )
        .chain(
            module
                .traits
                .iter()
                .flat_map(|t| t.methods.iter().map(|m| m.name.clone())),
        )
        .chain(
            module
                .impls
                .iter()
                .flat_map(|i| i.methods.iter().map(|m| m.name.clone())),
        )
        .collect();
    render_source_with_names(module, variant, &names)
}

/// Render one file while a project-wide set of function names decides whether a
/// call is a user function or a builtin alias.
pub fn render_source_with_names(
    module: &Module,
    variant: &Variant,
    user_fns: &HashSet<String>,
) -> String {
    let renderer = Renderer { variant, user_fns };
    let mut out = String::new();
    let mut wrote_import = false;
    for imp in &module.imports {
        out.push_str(renderer.kw(Keyword::Import));
        out.push(' ');
        out.push('"');
        out.push_str(&escape_string(&imp.path));
        out.push('"');
        renderer.stmt_end(&mut out);
        wrote_import = true;
    }
    if wrote_import && !(module.structs.is_empty() && module.fns.is_empty()) {
        out.push('\n');
    }
    let mut first = true;
    for e in &module.externs {
        if !first {
            out.push('\n');
        }
        first = false;
        renderer.emit_extern(&mut out, e);
    }
    for s in &module.structs {
        if !first {
            out.push('\n');
        }
        first = false;
        renderer.emit_struct(&mut out, s);
    }
    for e in &module.enums {
        if !first {
            out.push('\n');
        }
        first = false;
        renderer.emit_enum(&mut out, e);
    }
    for t in &module.traits {
        if !first {
            out.push('\n');
        }
        first = false;
        renderer.emit_trait(&mut out, t);
    }
    for imp in &module.impls {
        if !first {
            out.push('\n');
        }
        first = false;
        renderer.emit_trait_impl(&mut out, imp);
    }
    for f in &module.fns {
        if !first {
            out.push('\n');
        }
        first = false;
        renderer.emit_fn(&mut out, f);
    }
    out
}

fn pad(depth: usize) -> String {
    "  ".repeat(depth)
}

struct Renderer<'a> {
    variant: &'a Variant,
    /// User functions shadow builtins; the formatter must not re-spell them as
    /// Chinese builtin aliases.
    user_fns: &'a HashSet<String>,
}

impl Renderer<'_> {
    fn kw(&self, k: Keyword) -> &'static str {
        self.variant.spell(k)
    }

    /// Compact variants end statements at the newline; the English surface
    /// keeps explicit semicolons for familiarity.
    fn stmt_end(&self, out: &mut String) {
        if !self.variant.compact {
            out.push(';');
        }
        out.push('\n');
    }

    fn ty(&self, t: &Type) -> String {
        match t {
            Type::Int => self.kw(Keyword::TypeInt).to_string(),
            Type::Float => self.kw(Keyword::TypeFloat).to_string(),
            Type::Bool => self.kw(Keyword::TypeBool).to_string(),
            Type::Str => self.kw(Keyword::TypeString).to_string(),
            Type::List(inner) => format!("[{}]", self.ty(inner)),
            Type::Map(key, value) => format!("{{{}: {}}}", self.ty(key), self.ty(value)),
            Type::Result(inner) => {
                let name = crate::lang::result_type_spell(self.variant);
                format!("{name}[{}]", self.ty(inner))
            }
            Type::Json => "Json".to_string(),
            Type::Fn(params, ret) => {
                let mut s = format!("{}(", self.kw(Keyword::Fn));
                for (i, p) in params.iter().enumerate() {
                    if i > 0 {
                        s.push_str(", ");
                    }
                    s.push_str(&self.ty(p));
                }
                s.push_str(") -> ");
                s.push_str(&self.ty(ret));
                s
            }
            Type::Named(name) => name.clone(),
            Type::Param(name) => name.clone(),
            Type::Generic(name, args) => {
                let mut s = format!("{name}<");
                for (i, arg) in args.iter().enumerate() {
                    if i > 0 {
                        s.push_str(", ");
                    }
                    s.push_str(&self.ty(arg));
                }
                s.push('>');
                s
            }
            Type::Unit => "unit".to_string(),
        }
    }

    fn emit_extern(&self, out: &mut String, e: &ExternDecl) {
        out.push_str(self.kw(Keyword::Extern));
        out.push(' ');
        out.push_str(self.kw(Keyword::Fn));
        out.push(' ');
        out.push_str(&e.name);
        out.push('(');
        for (i, p) in e.params.iter().enumerate() {
            if i > 0 {
                out.push_str(", ");
            }
            out.push_str(&p.name);
            out.push_str(": ");
            out.push_str(&self.ty(&p.ty));
        }
        out.push(')');
        if !matches!(e.ret, Type::Unit) {
            out.push_str(" -> ");
            out.push_str(&self.ty(&e.ret));
        }
        self.stmt_end(out);
    }

    fn emit_struct(&self, out: &mut String, s: &StructDecl) {
        out.push_str(self.kw(Keyword::Struct));
        out.push(' ');
        out.push_str(&s.name);
        if !s.type_params.is_empty() {
            out.push('<');
            out.push_str(&s.type_params.join(", "));
            out.push('>');
        }
        out.push_str(" {\n");
        for field in &s.fields {
            out.push_str("  ");
            out.push_str(&field.name);
            out.push_str(": ");
            out.push_str(&self.ty(&field.ty));
            out.push_str(",\n");
        }
        for m in &s.methods {
            self.emit_method(out, m, 1);
        }
        out.push_str("}\n");
    }

    fn emit_enum(&self, out: &mut String, e: &EnumDecl) {
        out.push_str(self.kw(Keyword::Enum));
        out.push(' ');
        out.push_str(&e.name);
        if !e.type_params.is_empty() {
            out.push('<');
            out.push_str(&e.type_params.join(", "));
            out.push('>');
        }
        out.push_str(" {\n");
        for variant in &e.variants {
            out.push_str("  ");
            out.push_str(&variant.name);
            if !variant.payload.is_empty() {
                out.push('(');
                for (i, ty) in variant.payload.iter().enumerate() {
                    if i > 0 {
                        out.push_str(", ");
                    }
                    out.push_str(&self.ty(ty));
                }
                out.push(')');
            }
            out.push_str(",\n");
        }
        for m in &e.methods {
            self.emit_method(out, m, 1);
        }
        out.push_str("}\n");
    }

    fn emit_trait(&self, out: &mut String, t: &TraitDecl) {
        out.push_str(self.kw(Keyword::Trait));
        out.push(' ');
        out.push_str(&t.name);
        out.push_str(" {\n");
        for m in &t.methods {
            out.push_str("  ");
            out.push_str(self.kw(Keyword::Fn));
            out.push(' ');
            out.push_str(&m.name);
            out.push('(');
            for (i, p) in m.params.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                out.push_str(&p.name);
                if p.name != "self" {
                    out.push_str(": ");
                    out.push_str(&self.ty(&p.ty));
                }
            }
            out.push(')');
            if !matches!(m.ret, Type::Unit) {
                out.push_str(" -> ");
                out.push_str(&self.ty(&m.ret));
            }
            self.stmt_end(out);
        }
        out.push_str("}\n");
    }

    fn emit_trait_impl(&self, out: &mut String, imp: &ImplDecl) {
        out.push_str(self.kw(Keyword::Impl));
        out.push(' ');
        out.push_str(&imp.trait_name);
        out.push(' ');
        // `for` is shared with loops; use the literal English word here so the
        // impl reads unambiguously in every variant.
        out.push_str("for");
        out.push(' ');
        out.push_str(&imp.type_name);
        out.push_str(" {\n");
        for m in &imp.methods {
            self.emit_method(out, m, 1);
        }
        out.push_str("}\n");
    }

    fn emit_method(&self, out: &mut String, m: &FnDecl, depth: usize) {
        let pad = pad(depth);
        out.push_str(&pad);
        out.push_str(self.kw(Keyword::Fn));
        out.push(' ');
        out.push_str(&m.name);
        out.push('(');
        for (i, p) in m.params.iter().enumerate() {
            if i > 0 {
                out.push_str(", ");
            }
            out.push_str(&p.name);
            // The receiver is written as a bare `self`.
            if p.name != "self" {
                out.push_str(": ");
                out.push_str(&self.ty(&p.ty));
            }
        }
        out.push(')');
        if !matches!(m.ret, Type::Unit) {
            out.push_str(" -> ");
            out.push_str(&self.ty(&m.ret));
        }
        self.emit_contracts(out, &m.requires, &m.ensures, depth + 1);
        out.push_str(" {\n");
        for s in &m.body {
            self.emit_stmt(out, s, depth + 1);
        }
        out.push_str(&pad);
        out.push_str("}\n");
    }

    fn emit_fn(&self, out: &mut String, f: &FnDecl) {
        out.push_str(self.kw(Keyword::Fn));
        out.push(' ');
        out.push_str(&f.name);
        if !f.type_params.is_empty() {
            out.push('<');
            for (i, tp) in f.type_params.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                out.push_str(&tp.name);
                if !tp.bounds.is_empty() {
                    out.push_str(": ");
                    out.push_str(&tp.bounds.join(" + "));
                }
            }
            out.push('>');
        }
        out.push('(');
        for (i, p) in f.params.iter().enumerate() {
            if i > 0 {
                out.push_str(", ");
            }
            out.push_str(&p.name);
            out.push_str(": ");
            out.push_str(&self.ty(&p.ty));
        }
        out.push(')');
        if !matches!(f.ret, Type::Unit) {
            out.push_str(" -> ");
            out.push_str(&self.ty(&f.ret));
        }
        self.emit_contracts(out, &f.requires, &f.ensures, 1);
        out.push_str(" {\n");
        for s in &f.body {
            self.emit_stmt(out, s, 1);
        }
        out.push_str("}\n");
    }

    fn emit_contracts(&self, out: &mut String, requires: &[Expr], ensures: &[Expr], depth: usize) {
        if requires.is_empty() && ensures.is_empty() {
            return;
        }
        let pad = pad(depth);
        for req in requires {
            out.push('\n');
            out.push_str(&pad);
            out.push_str("requires ");
            out.push_str(&self.expr(req));
        }
        for ens in ensures {
            out.push('\n');
            out.push_str(&pad);
            out.push_str("ensures ");
            out.push_str(&self.expr(ens));
        }
    }

    fn emit_stmt(&self, out: &mut String, stmt: &Stmt, depth: usize) {
        let pad = pad(depth);
        match &stmt.kind {
            StmtKind::Let {
                name,
                mutable,
                ty: ann,
                init,
            } => {
                out.push_str(&pad);
                if *mutable && self.variant.compact {
                    out.push_str("设");
                } else {
                    out.push_str(self.kw(Keyword::Let));
                    if *mutable {
                        out.push(' ');
                        out.push_str(self.kw(Keyword::Mut));
                    }
                }
                out.push(' ');
                out.push_str(name);
                // Keep the author's choice: an omitted annotation stays
                // omitted, so `xuan fmt` does not add type tokens the model
                // did not write.
                if let Some(t) = ann {
                    out.push_str(": ");
                    out.push_str(&self.ty(t));
                }
                out.push_str(" = ");
                out.push_str(&self.expr(init));
                self.stmt_end(out);
            }
            StmtKind::Set { target, value } => {
                out.push_str(&pad);
                out.push_str(&self.expr(target));
                out.push_str(" = ");
                out.push_str(&self.expr(value));
                self.stmt_end(out);
            }
            StmtKind::If { .. } => {
                let rendered = self.render_if(stmt, depth);
                out.push_str(&rendered);
            }
            StmtKind::While { cond, body } => {
                out.push_str(&pad);
                out.push_str(self.kw(Keyword::While));
                out.push(' ');
                out.push_str(&self.expr(cond));
                out.push_str(" {\n");
                for s in body {
                    self.emit_stmt(out, s, depth + 1);
                }
                out.push_str(&pad);
                out.push_str("}\n");
            }
            StmtKind::For {
                var,
                start,
                end,
                inclusive,
                body,
            } => {
                out.push_str(&pad);
                out.push_str(self.kw(Keyword::For));
                out.push(' ');
                out.push_str(var);
                out.push(' ');
                out.push_str(self.kw(Keyword::In));
                out.push(' ');
                out.push_str(&self.expr(start));
                out.push_str(if *inclusive { "..=" } else { ".." });
                out.push_str(&self.expr(end));
                out.push_str(" {\n");
                for s in body {
                    self.emit_stmt(out, s, depth + 1);
                }
                out.push_str(&pad);
                out.push_str("}\n");
            }
            StmtKind::ForEach {
                var,
                var2,
                iterable,
                body,
            } => {
                out.push_str(&pad);
                out.push_str(self.kw(Keyword::For));
                out.push(' ');
                out.push_str(var);
                if let Some(second) = var2 {
                    out.push_str(", ");
                    out.push_str(second);
                }
                out.push(' ');
                out.push_str(self.kw(Keyword::In));
                out.push(' ');
                out.push_str(&self.expr(iterable));
                out.push_str(" {\n");
                for s in body {
                    self.emit_stmt(out, s, depth + 1);
                }
                out.push_str(&pad);
                out.push_str("}\n");
            }
            StmtKind::Match { scrutinee, arms } => {
                out.push_str(&pad);
                out.push_str(self.kw(Keyword::Match));
                out.push(' ');
                out.push_str(&self.expr(scrutinee));
                out.push_str(" {\n");
                for arm in arms {
                    out.push_str(&pad);
                    out.push_str("  ");
                    match &arm.pattern {
                        Pattern::Wildcard => out.push('_'),
                        Pattern::Variant {
                            enum_name,
                            variant,
                            binds,
                        } => {
                            if let Some(owner) = enum_name {
                                out.push_str(owner);
                                out.push_str("::");
                            }
                            out.push_str(variant);
                            if !binds.is_empty() {
                                out.push('(');
                                out.push_str(&binds.join(", "));
                                out.push(')');
                            }
                        }
                    }
                    out.push_str(" => {\n");
                    for s in &arm.body {
                        self.emit_stmt(out, s, depth + 2);
                    }
                    out.push_str(&pad);
                    out.push_str("  }\n");
                }
                out.push_str(&pad);
                out.push_str("}\n");
            }
            StmtKind::Return(value) => {
                out.push_str(&pad);
                out.push_str(self.kw(Keyword::Return));
                if let Some(e) = value {
                    out.push(' ');
                    out.push_str(&self.expr(e));
                }
                self.stmt_end(out);
            }
            StmtKind::Break => {
                out.push_str(&pad);
                out.push_str(self.kw(Keyword::Break));
                self.stmt_end(out);
            }
            StmtKind::Continue => {
                out.push_str(&pad);
                out.push_str(self.kw(Keyword::Continue));
                self.stmt_end(out);
            }
            StmtKind::Print(value) => {
                out.push_str(&pad);
                out.push_str(self.kw(Keyword::Print));
                if self.variant.compact {
                    out.push(' ');
                    out.push_str(&self.expr(value));
                } else {
                    out.push('(');
                    out.push_str(&self.expr(value));
                    out.push(')');
                }
                self.stmt_end(out);
            }
            StmtKind::ExprStmt(e) => {
                out.push_str(&pad);
                out.push_str(&self.expr(e));
                self.stmt_end(out);
            }
        }
    }

    fn render_if(&self, stmt: &Stmt, depth: usize) -> String {
        let StmtKind::If {
            cond,
            then_body,
            else_body,
        } = &stmt.kind
        else {
            return String::new();
        };
        let pad = pad(depth);
        let mut out = String::new();
        out.push_str(&pad);
        out.push_str(self.kw(Keyword::If));
        out.push(' ');
        out.push_str(&self.expr(cond));
        out.push_str(" {\n");
        for s in then_body {
            self.emit_stmt(&mut out, s, depth + 1);
        }
        out.push_str(&pad);
        out.push('}');
        match else_body {
            None => out.push('\n'),
            Some(ElseBranch::Else(body)) => {
                out.push_str(&format!(" {} {{\n", self.kw(Keyword::Else)));
                for s in body {
                    self.emit_stmt(&mut out, s, depth + 1);
                }
                out.push_str(&pad);
                out.push_str("}\n");
            }
            Some(ElseBranch::ElseIf(inner)) => {
                out.push_str(&format!(" {} ", self.kw(Keyword::Else)));
                let inner_src = self.render_if(inner, depth);
                out.push_str(inner_src.trim_start());
            }
        }
        out
    }

    fn expr(&self, e: &Expr) -> String {
        match &e.kind {
            ExprKind::Int(n) => n.to_string(),
            ExprKind::Float(n) => format!("{n:?}"),
            ExprKind::Bool(b) => self
                .kw(if *b { Keyword::True } else { Keyword::False })
                .to_string(),
            ExprKind::Str(s) => format!("\"{}\"", escape_string(s)),
            ExprKind::Var(name) => name.clone(),
            ExprKind::List(items) => {
                let mut s = String::from("[");
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        s.push_str(", ");
                    }
                    s.push_str(&self.expr(item));
                }
                s.push(']');
                s
            }
            ExprKind::MapLit(pairs) => {
                let mut s = String::from("{");
                for (i, (key, value)) in pairs.iter().enumerate() {
                    if i > 0 {
                        s.push_str(", ");
                    }
                    s.push_str(&self.expr(key));
                    s.push_str(": ");
                    s.push_str(&self.expr(value));
                }
                s.push('}');
                s
            }
            ExprKind::Index(list, index) => {
                format!("{}[{}]", self.expr(list), self.expr(index))
            }
            ExprKind::Slice {
                object,
                start,
                end,
                inclusive,
            } => format!(
                "{}[{}..{}{}]",
                self.expr(object),
                self.expr(start),
                if *inclusive { "=" } else { "" },
                self.expr(end)
            ),
            ExprKind::Field(object, field) => {
                format!("{}.{}", self.expr(object), field)
            }
            ExprKind::StructLit {
                name,
                type_args,
                fields,
            } => {
                let mut s = format!("{name}");
                if !type_args.is_empty() {
                    s.push_str("::<");
                    for (i, arg) in type_args.iter().enumerate() {
                        if i > 0 {
                            s.push_str(", ");
                        }
                        s.push_str(&self.ty(arg));
                    }
                    s.push('>');
                }
                s.push_str(" { ");
                for (i, (field, value)) in fields.iter().enumerate() {
                    if i > 0 {
                        s.push_str(", ");
                    }
                    s.push_str(field);
                    s.push_str(": ");
                    s.push_str(&self.expr(value));
                }
                s.push_str(" }");
                s
            }
            ExprKind::EnumLit {
                enum_name,
                type_args,
                variant,
                args,
            } => {
                let mut s = format!("{enum_name}");
                if !type_args.is_empty() {
                    s.push_str("::<");
                    for (i, arg) in type_args.iter().enumerate() {
                        if i > 0 {
                            s.push_str(", ");
                        }
                        s.push_str(&self.ty(arg));
                    }
                    s.push('>');
                }
                s.push_str("::");
                s.push_str(variant);
                if !args.is_empty() {
                    s.push('(');
                    for (i, arg) in args.iter().enumerate() {
                        if i > 0 {
                            s.push_str(", ");
                        }
                        s.push_str(&self.expr(arg));
                    }
                    s.push(')');
                }
                s
            }
            ExprKind::Unary(UnOp::Not, inner) => format!("!{}", self.expr(inner)),
            ExprKind::Unary(UnOp::Neg, inner) => format!("-{}", self.expr(inner)),
            ExprKind::Binary(op, l, r) => format!(
                "({} {} {})",
                self.expr(l),
                op.symbol(),
                self.expr(r)
            ),
            ExprKind::Call(name, args) => {
                let spelling = if self.user_fns.contains(name) {
                    name.clone()
                } else {
                    let canonical = match crate::lang::canonical_builtin(name) {
                        Some(canonical) => canonical,
                        None => name.as_str(),
                    };
                    let spelled = crate::lang::builtin_spell(self.variant, canonical);
                    // A Chinese builtin spelling can collide with an imported
                    // user function. Fall back to the written name, which is
                    // known to be a builtin.
                    if self.user_fns.contains(&spelled) {
                        name.clone()
                    } else {
                        spelled
                    }
                };
                let mut s = format!("{spelling}(");
                for (i, a) in args.iter().enumerate() {
                    if i > 0 {
                        s.push_str(", ");
                    }
                    s.push_str(&self.expr(a));
                }
                s.push(')');
                s
            }
            ExprKind::Propagate(inner) => format!("{}?", self.expr(inner)),
            ExprKind::Closure { params, ret, body } => {
                let mut s = format!("{}(", self.kw(Keyword::Fn));
                for (i, (name, annotation)) in params.iter().enumerate() {
                    if i > 0 {
                        s.push_str(", ");
                    }
                    s.push_str(name);
                    if let Some(ty) = annotation {
                        s.push_str(": ");
                        s.push_str(&self.ty(ty));
                    }
                }
                s.push(')');
                if let Some(ty) = ret {
                    s.push_str(" -> ");
                    s.push_str(&self.ty(ty));
                }
                if body.len() == 1 {
                    if let StmtKind::ExprStmt(e) = &body[0].kind {
                        s.push_str(&format!(" {{ {} }}", self.expr(e)));
                        return s;
                    }
                }
                s.push_str(" {\n");
                for stmt in body {
                    self.emit_stmt(&mut s, stmt, 1);
                }
                s.push('}');
                s
            }
        }
    }
}

fn escape_string(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            '\0' => out.push_str("\\0"),
            // Braces start interpolation in Xuan source; a literal brace in the
            // AST must round-trip as `{{` / `}}`.
            '{' => out.push_str("{{"),
            '}' => out.push_str("}}"),
            other => out.push(other),
        }
    }
    out
}
