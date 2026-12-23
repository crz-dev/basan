//! Multi-file project loading.
//!
//! A Xuan project is a directory of `.xn` files connected by `import "path"`
//! lines. Imports are textual inclusions, resolved relative to the importing
//! file: every struct and function joins one global namespace. Loading assigns
//! each file a disjoint line range so merged diagnostics can be mapped back to
//! the file they came from.

use crate::ast::*;
use crate::diag::{Diag, Span};
use crate::lexer;
use crate::parser;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct FileRange {
    pub path: PathBuf,
    pub start: u32,
    pub end: u32,
}

pub struct Project {
    pub module: Module,
    pub files: Vec<FileRange>,
}

struct Loader {
    files: Vec<FileRange>,
    loaded: HashSet<PathBuf>,
    next_line: u32,
    next_expr_id: u32,
    diags: Vec<Diag>,
    /// The entry file's in-memory text, used by the language server so
    /// diagnostics match an unsaved buffer.
    entry_source: Option<(PathBuf, String)>,
}

pub fn load(entry: &Path) -> Result<Project, Vec<Diag>> {
    load_inner(entry, None)
}

/// Load a project while taking the entry file's contents from memory.
pub fn load_with_source(entry: &Path, source: &str) -> Result<Project, Vec<Diag>> {
    load_inner(entry, Some(source))
}

fn load_inner(entry: &Path, source: Option<&str>) -> Result<Project, Vec<Diag>> {
    let mut loader = Loader {
        files: Vec::new(),
        loaded: HashSet::new(),
        next_line: 1,
        next_expr_id: 0,
        diags: Vec::new(),
        entry_source: source.map(|text| {
            (
                fs::canonicalize(entry).unwrap_or_else(|_| entry.to_path_buf()),
                text.to_string(),
            )
        }),
    };
    match loader.file(entry) {
        Ok(module) => Ok(Project {
            module,
            files: loader.files,
        }),
        Err(()) => Err(loader.diags),
    }
}

impl Loader {
    fn file(&mut self, path: &Path) -> Result<Module, ()> {
        let key = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        if !self.loaded.insert(key.clone()) {
            // Already included (also breaks import cycles).
            return Ok(Module {
                imports: Vec::new(),
                externs: Vec::new(),
                structs: Vec::new(),
                enums: Vec::new(),
                traits: Vec::new(),
                impls: Vec::new(),
                fns: Vec::new(),
            });
        }
        let display = path.display().to_string();
        let source = match &self.entry_source {
            Some((entry, text)) if *entry == key => text.clone(),
            _ => match fs::read_to_string(path) {
                Ok(source) => source,
                Err(e) => {
                    self.diags.push(
                        Diag::new(
                            Span::new(1, 1),
                            format!("cannot read `{}`: {e}", path.display()),
                        )
                        .with_file(display),
                    );
                    return Err(());
                }
            },
        };

        let start = self.next_line;
        let lines = source.matches('\n').count() as u32 + 1;
        let end = start + lines - 1;
        self.next_line = end + 1;
        self.files.push(FileRange {
            path: path.to_path_buf(),
            start,
            end,
        });

        let tokens = match lexer::lex_at(&source, start) {
            Ok(tokens) => tokens,
            Err(diag) => {
                self.diags.push(rebase(diag, start, &display));
                return Err(());
            }
        };
        let mut parsed = match parser::parse(&tokens) {
            Ok(module) => module,
            Err(diag) => {
                self.diags.push(rebase(diag, start, &display));
                return Err(());
            }
        };
        // Each file is parsed independently, so expression ids restart at
        // zero. Renumber across the project: the checker stores types by id.
        renumber_module(&mut parsed, &mut self.next_expr_id);

        let parent = path.parent().unwrap_or_else(|| Path::new("."));
        let mut externs = Vec::new();
        let mut structs = Vec::new();
        let mut enums = Vec::new();
        let mut traits = Vec::new();
        let mut impls = Vec::new();
        let mut fns = Vec::new();
        for import in &parsed.imports {
            if import.path.is_empty() {
                continue;
            }
            let resolved = parent.join(&import.path);
            if !resolved.exists() {
                self.diags.push(
                    rebase(
                        Diag::new(
                            import.span,
                            format!(
                                "cannot import `{}` (looked for {})",
                                import.path,
                                resolved.display()
                            ),
                        ),
                        start,
                        &display,
                    )
                    .with_hint("paths are relative to the importing file"),
                );
                return Err(());
            }
            let sub = self.file(&resolved)?;
            externs.extend(sub.externs);
            structs.extend(sub.structs);
            enums.extend(sub.enums);
            traits.extend(sub.traits);
            impls.extend(sub.impls);
            fns.extend(sub.fns);
        }
        externs.extend(parsed.externs);
        structs.extend(parsed.structs);
        enums.extend(parsed.enums);
        traits.extend(parsed.traits);
        impls.extend(parsed.impls);
        fns.extend(parsed.fns);
        Ok(Module {
            imports: parsed.imports,
            externs,
            structs,
            enums,
            traits,
            impls,
            fns,
        })
    }
}

/// Turn a span in the merged line space back into a span in its own file.
fn rebase(diag: Diag, start: u32, file: &str) -> Diag {
    let mut diag = diag.with_file(file);
    diag.span.line = diag.span.line.saturating_sub(start) + 1;
    diag
}

/// Map checker diagnostics (which only have merged line numbers) back to files.
pub fn remap(diags: &mut [Diag], files: &[FileRange]) {
    for diag in diags {
        if diag.file.is_some() {
            continue;
        }
        if let Some(file) = files
            .iter()
            .find(|f| diag.span.line >= f.start && diag.span.line <= f.end)
        {
            diag.span.line = diag.span.line - file.start + 1;
            diag.file = Some(file.path.display().to_string());
        }
    }
}

fn renumber_fn(f: &mut FnDecl, next: &mut u32) {
    for req in &mut f.requires {
        renumber_expr(req, next);
    }
    for ens in &mut f.ensures {
        renumber_expr(ens, next);
    }
    renumber_stmts(&mut f.body, next);
}

fn renumber_module(module: &mut Module, next: &mut u32) {
    for f in &mut module.fns {
        renumber_fn(f, next);
    }
    for s in &mut module.structs {
        for m in &mut s.methods {
            renumber_fn(m, next);
        }
    }
    for e in &mut module.enums {
        for m in &mut e.methods {
            renumber_fn(m, next);
        }
    }
    for imp in &mut module.impls {
        for m in &mut imp.methods {
            renumber_fn(m, next);
        }
    }
}

fn renumber_stmts(stmts: &mut [Stmt], next: &mut u32) {
    for stmt in stmts {
        match &mut stmt.kind {
            StmtKind::Let { init, .. } => renumber_expr(init, next),
            StmtKind::Set { target, value } => {
                renumber_expr(target, next);
                renumber_expr(value, next);
            }
            StmtKind::If {
                cond,
                then_body,
                else_body,
            } => {
                renumber_expr(cond, next);
                renumber_stmts(then_body, next);
                match else_body {
                    Some(ElseBranch::Else(body)) => renumber_stmts(body, next),
                    Some(ElseBranch::ElseIf(inner)) => {
                        renumber_stmts(std::slice::from_mut(inner), next)
                    }
                    None => {}
                }
            }
            StmtKind::While { cond, body } => {
                renumber_expr(cond, next);
                renumber_stmts(body, next);
            }
            StmtKind::For {
                start, end, body, ..
            } => {
                renumber_expr(start, next);
                renumber_expr(end, next);
                renumber_stmts(body, next);
            }
            StmtKind::ForEach { iterable, body, .. } => {
                renumber_expr(iterable, next);
                renumber_stmts(body, next);
            }
            StmtKind::Match { scrutinee, arms } => {
                renumber_expr(scrutinee, next);
                for arm in arms {
                    renumber_stmts(&mut arm.body, next);
                }
            }
            StmtKind::Return(Some(e)) | StmtKind::Print(e) | StmtKind::ExprStmt(e) => {
                renumber_expr(e, next)
            }
            StmtKind::Return(None) | StmtKind::Break | StmtKind::Continue => {}
        }
    }
}

fn renumber_expr(e: &mut Expr, next: &mut u32) {
    e.id = *next;
    *next += 1;
    match &mut e.kind {
        ExprKind::List(items) => {
            for item in items {
                renumber_expr(item, next);
            }
        }
        ExprKind::MapLit(pairs) => {
            for (key, value) in pairs {
                renumber_expr(key, next);
                renumber_expr(value, next);
            }
        }
        ExprKind::Index(list, index) => {
            renumber_expr(list, next);
            renumber_expr(index, next);
        }
        ExprKind::Slice {
            object, start, end, ..
        } => {
            renumber_expr(object, next);
            renumber_expr(start, next);
            renumber_expr(end, next);
        }
        ExprKind::Field(object, _) => renumber_expr(object, next),
        ExprKind::StructLit { fields, .. } => {
            for (_, value) in fields {
                renumber_expr(value, next);
            }
        }
        ExprKind::Unary(_, inner) | ExprKind::Propagate(inner) => renumber_expr(inner, next),
        ExprKind::Binary(_, l, r) => {
            renumber_expr(l, next);
            renumber_expr(r, next);
        }
        ExprKind::Call(_, args) => {
            for arg in args {
                renumber_expr(arg, next);
            }
        }
        ExprKind::EnumLit { args, .. } => {
            for arg in args {
                renumber_expr(arg, next);
            }
        }
        ExprKind::Closure { body, .. } => renumber_stmts(body, next),
        ExprKind::Int(_)
        | ExprKind::Float(_)
        | ExprKind::Bool(_)
        | ExprKind::Str(_)
        | ExprKind::Var(_) => {}
    }
}
