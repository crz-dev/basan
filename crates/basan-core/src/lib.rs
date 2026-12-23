//! Xuan: an experimental, AI-oriented programming language.
//!
//! The pipeline is deliberately split so that every stage is inspectable:
//! source -> tokens -> AST -> checked AST -> canonical IR -> Rust source.

pub mod ast;
pub mod check;
pub mod codegen;
pub mod diag;
pub mod fuzz;
pub mod ir;
pub mod lang;
pub mod lexer;
pub mod load;
pub mod manifest;
pub mod parser;
pub mod render;
pub mod smt;

use std::fs;
use std::path::Path;

pub use ast::{Expr, ExprKind, FnDecl, Module, Stmt, StmtKind, Type};
pub use check::Checked;
pub use diag::{Diag, Span};
pub use lang::Variant;

/// A fully compiled Xuan module: source is parsed/checked once, then IR and
/// Rust can be produced independently.
#[derive(Debug)]
pub struct Compiled {
    pub module: Module,
    pub checked: Checked,
    pub ir: String,
}

/// Compile Xuan source to canonical IR. Rust generation is a separate step so
/// that IR-only experiments (e.g. code translation) need no backend.
pub fn compile(source: &str) -> Result<Compiled, Vec<Diag>> {
    let tokens = lexer::lex(source).map_err(|d| vec![d])?;
    let module = parser::parse(&tokens).map_err(|d| vec![d])?;
    let checked = check::check(module)?;
    let ir = ir::emit(&checked);
    Ok(Compiled {
        module: checked.module.clone(),
        checked,
        ir,
    })
}

/// Compile source straight to Rust.
pub fn compile_to_rust(source: &str) -> Result<CompiledRust, Vec<Diag>> {
    let compiled = compile(source)?;
    let rust = codegen::emit(&compiled.checked);
    Ok(CompiledRust { compiled, rust })
}

#[derive(Debug)]
pub struct CompiledRust {
    pub compiled: Compiled,
    pub rust: String,
}

/// Compile one file plus every file it imports, in one namespace.
pub fn compile_file(path: &Path) -> Result<CompiledRust, Vec<Diag>> {
    let project = load::load(path)?;
    let checked = match check::check(project.module) {
        Ok(checked) => checked,
        Err(mut diags) => {
            load::remap(&mut diags, &project.files);
            return Err(diags);
        }
    };
    let ir = ir::emit(&checked);
    let rust = codegen::emit(&checked);
    let module = checked.module.clone();
    Ok(CompiledRust {
        compiled: Compiled {
            module,
            checked,
            ir,
        },
        rust,
    })
}

/// Like `compile_file`, but the entry file's text comes from a buffer instead
/// of disk. The language server uses this so diagnostics match unsaved edits.
pub fn compile_file_with_source(path: &Path, source: &str) -> Result<CompiledRust, Vec<Diag>> {
    let project = load::load_with_source(path, source)?;
    let checked = match check::check(project.module) {
        Ok(checked) => checked,
        Err(mut diags) => {
            load::remap(&mut diags, &project.files);
            return Err(diags);
        }
    };
    let ir = ir::emit(&checked);
    let rust = codegen::emit(&checked);
    let module = checked.module.clone();
    Ok(CompiledRust {
        compiled: Compiled {
            module,
            checked,
            ir,
        },
        rust,
    })
}

/// Every function name reachable from `path`, used by the formatter so a call
/// to an imported user function is not re-spelled as a builtin alias.
pub fn project_names(
    path: &Path,
) -> Result<std::collections::HashSet<String>, Vec<Diag>> {
    let project = load::load(path)?;
    Ok(project
        .module
        .fns
        .iter()
        .map(|f| f.name.clone())
        .chain(project.module.externs.iter().map(|e| e.name.clone()))
        .chain(
            project
                .module
                .structs
                .iter()
                .flat_map(|s| s.methods.iter().map(|m| m.name.clone())),
        )
        .chain(
            project
                .module
                .enums
                .iter()
                .flat_map(|e| e.methods.iter().map(|m| m.name.clone())),
        )
        .chain(
            project
                .module
                .traits
                .iter()
                .flat_map(|t| t.methods.iter().map(|m| m.name.clone())),
        )
        .chain(
            project
                .module
                .impls
                .iter()
                .flat_map(|i| i.methods.iter().map(|m| m.name.clone())),
        )
        .collect())
}

/// Compile a project for `xuan test`: like `compile_file`, but `main` is
/// optional and no Rust is generated here.
pub fn compile_for_tests(path: &Path) -> Result<Compiled, Vec<Diag>> {
    let project = load::load(path)?;
    let checked = match check::check_with_entry(project.module, false) {
        Ok(checked) => checked,
        Err(mut diags) => {
            load::remap(&mut diags, &project.files);
            return Err(diags);
        }
    };
    let ir = ir::emit(&checked);
    let module = checked.module.clone();
    Ok(Compiled {
        module,
        checked,
        ir,
    })
}

/// Compile a project for `xuan verify`: like `compile_for_tests`, `main` is
/// optional so pure library modules can be verified directly.
pub fn compile_for_verify(path: &Path) -> Result<Compiled, Vec<Diag>> {
    compile_for_tests(path)
}

/// Compile in-memory source for verification (`main` optional).
pub fn compile_source_for_verify(source: &str) -> Result<Compiled, Vec<Diag>> {
    let tokens = lexer::lex(source).map_err(|d| vec![d])?;
    let module = parser::parse(&tokens).map_err(|d| vec![d])?;
    let checked = check::check_with_entry(module, false)?;
    let ir = ir::emit(&checked);
    Ok(Compiled {
        module: checked.module.clone(),
        checked,
        ir,
    })
}

/// Every top-level function that `xuan test` should run.
pub fn test_functions(module: &Module) -> Vec<String> {
    module
        .fns
        .iter()
        .filter(|f| {
            (f.name.starts_with("test_") || f.name.starts_with("测试_")) && f.params.is_empty()
        })
        .map(|f| f.name.clone())
        .collect()
}

/// Parse one file without resolving imports or checking types. `xuan fmt` uses
/// this so a file can be formatted even when its imports are not available.
pub fn parse_file(path: &Path) -> Result<Module, Vec<Diag>> {    let file = path.display().to_string();
    let source = fs::read_to_string(path).map_err(|e| {
        vec![Diag::new(
            Span::new(1, 1),
            format!("cannot read `{file}`: {e}"),
        )
        .with_file(file.clone())]
    })?;
    let tokens = lexer::lex(&source).map_err(|d| vec![d.with_file(file.clone())])?;
    parser::parse(&tokens).map_err(|d| vec![d.with_file(file)])
}
