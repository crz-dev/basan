use crate::ast::*;
use crate::check::{CallKind, Checked};

/// Canonical, model-independent IR.
///
/// The format is a deterministic S-expression tree with explicit resolved
/// types. It deliberately contains no surface keywords from any variant, so
/// it can be used for cross-variant comparison and future backends.
pub fn emit(checked: &Checked) -> String {
    let mut out = String::new();
    out.push_str("; basan-ir v1\n(module\n");
    for s in &checked.module.structs {
        emit_struct(&mut out, checked, s, 1);
    }
    for e in &checked.module.enums {
        emit_enum(&mut out, checked, e, 1);
    }
    for t in &checked.module.traits {
        emit_trait(&mut out, t, 1);
    }
    for imp in &checked.module.impls {
        emit_impl(&mut out, checked, imp, 1);
    }
    for f in &checked.module.fns {
        emit_fn(&mut out, checked, f, 1);
    }
    out.push_str(")\n");
    out
}

fn emit_struct(out: &mut String, checked: &Checked, s: &StructDecl, depth: usize) {
    out.push_str(&pad(depth));
    out.push_str("(struct ");
    out.push_str(&s.name);
    if !s.type_params.is_empty() {
        out.push_str(&format!(" (type-params {})", s.type_params.join(" ")));
    }
    if s.fields.is_empty() && s.methods.is_empty() {
        out.push_str(")\n");
        return;
    }
    out.push('\n');
    for field in &s.fields {
        out.push_str(&pad(depth + 1));
        out.push_str(&format!("(field {} {})\n", field.name, field.ty));
    }
    for m in &s.methods {
        emit_method(out, checked, m, depth + 1);
    }
    out.push_str(&pad(depth));
    out.push_str(")\n");
}

fn emit_enum(out: &mut String, checked: &Checked, e: &EnumDecl, depth: usize) {
    out.push_str(&pad(depth));
    out.push_str("(enum ");
    out.push_str(&e.name);
    if !e.type_params.is_empty() {
        out.push_str(&format!(" (type-params {})", e.type_params.join(" ")));
    }
    if e.variants.is_empty() && e.methods.is_empty() {
        out.push_str(")\n");
        return;
    }
    out.push('\n');
    for variant in &e.variants {
        out.push_str(&pad(depth + 1));
        out.push_str(&format!("(variant {}", variant.name));
        for ty in &variant.payload {
            out.push_str(&format!(" {ty}"));
        }
        out.push_str(")\n");
    }
    for m in &e.methods {
        emit_method(out, checked, m, depth + 1);
    }
    out.push_str(&pad(depth));
    out.push_str(")\n");
}

fn emit_trait(out: &mut String, t: &TraitDecl, depth: usize) {
    out.push_str(&pad(depth));
    out.push_str("(trait ");
    out.push_str(&t.name);
    if t.methods.is_empty() {
        out.push_str(")\n");
        return;
    }
    out.push('\n');
    for m in &t.methods {
        emit_trait_method(out, m, depth + 1);
    }
    out.push_str(&pad(depth));
    out.push_str(")\n");
}

fn emit_trait_method(out: &mut String, m: &FnDecl, depth: usize) {
    out.push_str(&pad(depth));
    out.push_str(&format!("(method {} (", m.name));
    for (i, p) in m.params.iter().enumerate() {
        if i > 0 {
            out.push(' ');
        }
        out.push_str(&format!("({} {})", p.name, p.ty));
    }
    out.push_str(&format!(") {})\n", m.ret));
}

fn emit_impl(out: &mut String, checked: &Checked, imp: &ImplDecl, depth: usize) {
    out.push_str(&pad(depth));
    out.push_str(&format!(
        "(impl {} for {}",
        imp.trait_name, imp.type_name
    ));
    if imp.methods.is_empty() {
        out.push_str(")\n");
        return;
    }
    out.push('\n');
    for m in &imp.methods {
        emit_method(out, checked, m, depth + 1);
    }
    out.push_str(&pad(depth));
    out.push_str(")\n");
}

fn emit_method(out: &mut String, checked: &Checked, m: &FnDecl, depth: usize) {    out.push_str(&pad(depth));
    out.push_str(&format!("(method {} (", m.name));
    for (i, p) in m.params.iter().enumerate() {
        if i > 0 {
            out.push(' ');
        }
        out.push_str(&format!("({} {})", p.name, p.ty));
    }
    out.push_str(&format!(") {}", m.ret));
    if m.requires.is_empty() && m.ensures.is_empty() && m.body.is_empty() {
        out.push_str(")\n");
        return;
    }
    out.push('\n');
    for req in &m.requires {
        out.push_str(&pad(depth + 1));
        out.push_str(&format!("(requires {})\n", expr(checked, req)));
    }
    for ens in &m.ensures {
        out.push_str(&pad(depth + 1));
        out.push_str(&format!("(ensures {})\n", expr(checked, ens)));
    }
    for s in &m.body {
        emit_stmt(out, checked, s, depth + 1);
    }
    out.push_str(&pad(depth));
    out.push_str(")\n");
}

fn pattern_text(p: &Pattern) -> String {
    match p {
        Pattern::Wildcard => "_".to_string(),
        Pattern::Variant {
            enum_name,
            variant,
            binds,
        } => {
            let mut s = match enum_name {
                Some(owner) => format!("{owner}::{variant}"),
                None => variant.clone(),
            };
            if !binds.is_empty() {
                s.push_str(&format!(" ({})", binds.join(" ")));
            }
            s
        }
    }
}

fn pad(depth: usize) -> String {
    "  ".repeat(depth)
}

fn emit_fn(out: &mut String, checked: &Checked, f: &FnDecl, depth: usize) {
    out.push_str(&pad(depth));
    out.push_str("(fn ");
    out.push_str(&f.name);
    if !f.type_params.is_empty() {
        out.push_str(" (type-params");
        for tp in &f.type_params {
            out.push_str(&format!(" ({} {})", tp.name, tp.bounds.join(" ")));
        }
        out.push(')');
    }
    out.push_str(" (");
    for (i, p) in f.params.iter().enumerate() {
        if i > 0 {
            out.push(' ');
        }
        out.push_str(&format!("({} {})", p.name, p.ty));
    }
    out.push(')');
    out.push(' ');
    out.push_str(&format!("{}", f.ret));
    if f.requires.is_empty() && f.ensures.is_empty() && f.body.is_empty() {
        out.push_str(")\n");
        return;
    }
    out.push('\n');
    for req in &f.requires {
        out.push_str(&pad(depth + 1));
        out.push_str(&format!("(requires {})\n", expr(checked, req)));
    }
    for ens in &f.ensures {
        out.push_str(&pad(depth + 1));
        out.push_str(&format!("(ensures {})\n", expr(checked, ens)));
    }
    for s in &f.body {
        emit_stmt(out, checked, s, depth + 1);
    }
    out.push_str(&pad(depth));
    out.push_str(")\n");
}

fn emit_stmt(out: &mut String, checked: &Checked, stmt: &Stmt, depth: usize) {
    out.push_str(&pad(depth));
    match &stmt.kind {
        StmtKind::Let {
            name,
            mutable,
            init,
            ..
        } => {
            out.push_str("(let ");
            if *mutable {
                out.push_str("mut ");
            }
            out.push_str(name);
            out.push(' ');
            out.push_str(&format!("{}", checked.expr_type(init)));
            out.push(' ');
            out.push_str(&expr(checked, init));
            out.push_str(")\n");
        }
        StmtKind::Set { target, value } => {
            out.push_str(&format!("(set {} {})\n", expr(checked, target), expr(checked, value)));
        }
        StmtKind::If {
            cond,
            then_body,
            else_body,
        } => {
            out.push_str("(if ");
            out.push_str(&expr(checked, cond));
            out.push('\n');
            out.push_str(&pad(depth + 1));
            out.push_str("(then\n");
            for s in then_body {
                emit_stmt(out, checked, s, depth + 2);
            }
            out.push_str(&pad(depth + 1));
            out.push_str(")\n");
            if let Some(branch) = else_body {
                match branch {
                    ElseBranch::Else(body) => {
                        out.push_str(&pad(depth + 1));
                        out.push_str("(else\n");
                        for s in body {
                            emit_stmt(out, checked, s, depth + 2);
                        }
                        out.push_str(&pad(depth + 1));
                        out.push_str(")\n");
                    }
                    ElseBranch::ElseIf(inner) => {
                        out.push_str(&pad(depth + 1));
                        out.push_str("(else-if\n");
                        emit_stmt(out, checked, inner, depth + 2);
                        out.push_str(&pad(depth + 1));
                        out.push_str(")\n");
                    }
                }
            }
            out.push_str(&pad(depth));
            out.push_str(")\n");
        }
        StmtKind::While { cond, body } => {
            out.push_str("(while ");
            out.push_str(&expr(checked, cond));
            out.push('\n');
            for s in body {
                emit_stmt(out, checked, s, depth + 1);
            }
            out.push_str(&pad(depth));
            out.push_str(")\n");
        }
        StmtKind::For {
            var,
            start,
            end,
            inclusive,
            body,
        } => {
            let range = if *inclusive {
                "range-inclusive"
            } else {
                "range"
            };
            out.push_str(&format!(
                "(for {} ({} {} {})\n",
                var,
                range,
                expr(checked, start),
                expr(checked, end)
            ));
            for s in body {
                emit_stmt(out, checked, s, depth + 1);
            }
            out.push_str(&pad(depth));
            out.push_str(")\n");
        }
        StmtKind::ForEach {
            var,
            var2,
            iterable,
            body,
        } => {
            let mut head = format!("(foreach {}", var);
            if let Some(second) = var2 {
                head.push(' ');
                head.push_str(second);
            }
            head.push(' ');
            head.push_str(&expr(checked, iterable));
            out.push_str(&head);
            out.push('\n');
            for s in body {
                emit_stmt(out, checked, s, depth + 1);
            }
            out.push_str(&pad(depth));
            out.push_str(")\n");
        }
        StmtKind::Match { scrutinee, arms } => {
            out.push_str(&format!("(match {}\n", expr(checked, scrutinee)));
            for arm in arms {
                out.push_str(&pad(depth + 1));
                out.push_str(&format!("(case {}", pattern_text(&arm.pattern)));
                if arm.body.is_empty() {
                    out.push_str(")\n");
                } else {
                    out.push('\n');
                    for s in &arm.body {
                        emit_stmt(out, checked, s, depth + 2);
                    }
                    out.push_str(&pad(depth + 1));
                    out.push_str(")\n");
                }
            }
            out.push_str(&pad(depth));
            out.push_str(")\n");
        }
        StmtKind::Return(value) => match value {
            Some(e) => out.push_str(&format!("(return {})\n", expr(checked, e))),
            None => out.push_str("(return)\n"),
        },
        StmtKind::Break => out.push_str("(break)\n"),
        StmtKind::Continue => out.push_str("(continue)\n"),
        StmtKind::Print(value) => {
            out.push_str(&format!("(print {})\n", expr(checked, value)));
        }
        StmtKind::ExprStmt(e) => {
            out.push_str(&format!("(expr {})\n", expr(checked, e)));
        }
    }
}

fn expr(checked: &Checked, e: &Expr) -> String {
    match &e.kind {
        ExprKind::Int(n) => format!("(int {n})"),
        ExprKind::Float(n) => format!("(float {n:?})"),
        ExprKind::Bool(b) => format!("(bool {b})"),
        ExprKind::Str(s) => format!("(string \"{}\")", escape_string(s)),
        ExprKind::Var(name) => format!("(var {name})"),
        ExprKind::List(items) => {
            let mut s = String::from("(list");
            for item in items {
                s.push(' ');
                s.push_str(&expr(checked, item));
            }
            s.push(')');
            s
        }
        ExprKind::MapLit(pairs) => {
            let mut s = String::from("(map");
            for (key, value) in pairs {
                s.push_str(&format!(" (pair {} {})", expr(checked, key), expr(checked, value)));
            }
            s.push(')');
            s
        }
        ExprKind::Index(list, index) => {
            format!("(index {} {})", expr(checked, list), expr(checked, index))
        }
        ExprKind::Slice {
            object,
            start,
            end,
            inclusive,
        } => format!(
            "({} {} {} {})",
            if *inclusive { "slice-inclusive" } else { "slice" },
            expr(checked, object),
            expr(checked, start),
            expr(checked, end)
        ),
        ExprKind::Field(object, field) => {
            format!("(field {} {})", expr(checked, object), field)
        }
        ExprKind::StructLit { name, fields, .. } => {
            let mut s = format!("(new {name}");
            for (field, value) in fields {
                s.push_str(&format!(" ({} {})", field, expr(checked, value)));
            }
            s.push(')');
            s
        }
        ExprKind::EnumLit {
            enum_name,
            variant,
            args,
            ..
        } => {
            let mut s = format!("(variant {enum_name} {variant}");
            for arg in args {
                s.push(' ');
                s.push_str(&expr(checked, arg));
            }
            s.push(')');
            s
        }
        ExprKind::Unary(UnOp::Not, inner) => format!("(not {})", expr(checked, inner)),
        ExprKind::Unary(UnOp::Neg, inner) => format!("(neg {})", expr(checked, inner)),
        ExprKind::Binary(op, l, r) => {
            let name = match op {
                BinOp::Add => "add",
                BinOp::Sub => "sub",
                BinOp::Mul => "mul",
                BinOp::Div => "div",
                BinOp::Rem => "rem",
                BinOp::Eq => "eq",
                BinOp::Ne => "ne",
                BinOp::Lt => "lt",
                BinOp::Le => "le",
                BinOp::Gt => "gt",
                BinOp::Ge => "ge",
                BinOp::And => "and",
                BinOp::Or => "or",
            };
            format!("({} {} {})", name, expr(checked, l), expr(checked, r))
        }
        ExprKind::Call(name, args) => {
            let canonical = match checked.call_kind(e.id) {
                Some(CallKind::Builtin(name)) => name.as_str(),
                Some(CallKind::Function(name))
                | Some(CallKind::Extern(name))
                | Some(CallKind::Method(name)) => name.as_str(),
                Some(CallKind::Value) | None => name.as_str(),
                Some(CallKind::EnumVariant(_, variant)) => variant.as_str(),
            };
            let mut s = format!("(call {canonical}");
            for a in args {
                s.push(' ');
                s.push_str(&expr(checked, a));
            }
            s.push(')');
            s
        }
        ExprKind::Propagate(inner) => format!("(propagate {})", expr(checked, inner)),
        ExprKind::Closure { params, body, .. } => {
            let (param_types, ret) = checked
                .closure_signature(e.id)
                .cloned()
                .unwrap_or((Vec::new(), Type::Unit));
            let mut s = String::from("(fn (");
            for (i, (name, _)) in params.iter().enumerate() {
                if i > 0 {
                    s.push(' ');
                }
                let ty = param_types.get(i).cloned().unwrap_or(Type::Unit);
                s.push_str(&format!("({name} {ty})"));
            }
            s.push_str(&format!(") {ret}"));
            if body.is_empty() {
                s.push(')');
                return s;
            }
            s.push('\n');
            for stmt in body {
                emit_stmt(&mut s, checked, stmt, 1);
            }
            s.push(')');
            s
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
            other => out.push(other),
        }
    }
    out
}
