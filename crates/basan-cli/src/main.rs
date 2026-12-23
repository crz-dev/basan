use std::collections::hash_map::DefaultHasher;
use std::env;
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use basan_core::diag::render;
use basan_core::lang;
use basan_core::{render as render_src, CompiledRust};

mod json;
mod lsp;

const HELP: &str = "\
basan - verified micro-module language that compiles to drop-in Rust

Usage:
  basan verify <file.bsn> [--json] [--all] [--cases N]  Verify via Z3 + shrinking fuzzer
  basan emit <file.bsn> [--out FILE]     Verify and emit drop-in `pub` Rust module
  basan check <file.bsn> [--json]        Parse and type-check
  basan run <file.bsn> [--json] [-- args...]  Compile (cached) and run
  basan test <file.bsn>                  Run functions named `test_*`
  basan rust <file.bsn>                  Print generated Rust
  basan ir <file.bsn>                    Print canonical IR
  basan fmt <file.bsn> [--variant ID]    Format source (en, zh, hy)
  basan build <file.bsn> [--out DIR]     Emit a standalone Rust crate
  basan prompt [--variant en|zh]         Print a compact grammar card
  basan lsp [--variant ID]               Language server on stdin/stdout
  basan help

Options:
  --json               Machine-readable output for verify/check/run
  --all                verify: check no-panic obligations on uncontracted functions too
  --cases N            verify/emit: Tier-2 fuzzer case count (default 2000)
  --no-fuzz            verify: run Tier-1 Z3 only
  --no-verify          emit: skip verification before emitting Rust
  --no-debug-asserts   emit: omit runtime `debug_assert!` precondition guards
  --out PATH           emit/build: output file or directory
  --variant ID         en (default), zh, hy
  --write              fmt: rewrite the file in place
  --                   run: everything after it is passed to the program
";

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    match dispatch(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(code) => ExitCode::from(code),
    }
}

fn dispatch(args: &[String]) -> Result<(), u8> {
    let Some(cmd) = args.first().map(String::as_str) else {
        print!("{HELP}");
        return Ok(());
    };
    match cmd {
        "help" | "--help" | "-h" => {
            print!("{HELP}");
            Ok(())
        }
        "version" | "--version" | "-V" => {
            println!("basan {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        "prompt" | "grammar" => cmd_prompt(args),
        "lsp" => {
            let variant = flag(args, "--variant").unwrap_or_else(|| "en".to_string());
            lsp::run(&variant)
        }
        "check" | "verify" | "emit" | "ir" | "fmt" | "build" | "run" | "rust" | "test" => {
            let Some(file) = args.get(1) else {
                eprintln!("basan: `{cmd}` needs a .bsn file\n\n{HELP}");
                return Err(2);
            };
            match cmd {
                "check" => cmd_check(file, args),
                "verify" => cmd_verify(file, args),
                "emit" => cmd_emit(file, args),
                "ir" => cmd_ir(file),
                "fmt" => cmd_fmt(file, args),
                "build" => cmd_build(file, args),
                "run" => cmd_run(file, args),
                "rust" => cmd_rust(file),
                "test" => cmd_test(file),
                _ => unreachable!(),
            }
        }
        other => {
            eprintln!("basan: unknown command `{other}`\n\n{HELP}");
            Err(2)
        }
    }
}

fn compile(path: &str) -> Result<CompiledRust, u8> {
    basan_core::compile_file(Path::new(path)).map_err(|ds| {
        eprintln!("{}", render(&ds));
        1
    })
}

fn cmd_check(path: &str, args: &[String]) -> Result<(), u8> {
    if args.iter().any(|a| a == "--json") {
        match basan_core::compile_file(Path::new(path)) {
            Ok(out) => {
                println!(
                    "{{\"ok\":true,\"functions\":{},\"expressions\":{}}}",
                    out.compiled.module.fns.len(),
                    out.compiled.checked.expr_types.len()
                );
                Ok(())
            }
            Err(diags) => {
                let errors: Vec<String> = diags
                    .iter()
                    .map(|d| {
                        let file = d
                            .file
                            .as_deref()
                            .map(|f| format!("\"file\":\"{}\",", json_escape(f)))
                            .unwrap_or_default();
                        format!(
                            "{{{file}\"line\":{},\"col\":{},\"message\":\"{}\",\"hint\":{}}}",
                            d.span.line,
                            d.span.col,
                            json_escape(&d.message),
                            d.hint
                                .as_deref()
                                .map(|h| format!("\"{}\"", json_escape(h)))
                                .unwrap_or_else(|| "null".to_string())
                        )
                    })
                    .collect();
                println!("{{\"ok\":false,\"errors\":[{}]}}", errors.join(","));
                Err(1)
            }
        }
    } else {
        let out = compile(path)?;
        println!(
            "ok: {} function(s), {} expression id(s)",
            out.compiled.module.fns.len(),
            out.compiled.checked.expr_types.len()
        );
        Ok(())
    }
}

fn cmd_verify(path: &str, args: &[String]) -> Result<(), u8> {
    let as_json = args.iter().any(|a| a == "--json");
    let verify_all = args.iter().any(|a| a == "--all");
    let no_fuzz = args.iter().any(|a| a == "--no-fuzz");
    let fuzz_cases = if no_fuzz {
        0
    } else {
        flag(args, "--cases")
            .and_then(|v| v.parse::<usize>().ok())
            .unwrap_or(basan_core::fuzz::DEFAULT_FUZZ_CASES)
    };

    let compiled = match basan_core::compile_for_verify(Path::new(path)) {
        Ok(c) => c,
        Err(diags) => {
            if as_json {
                let errors: Vec<String> = diags
                    .iter()
                    .map(|d| {
                        let file = d
                            .file
                            .as_deref()
                            .map(|f| format!("\"file\":\"{}\",", json_escape(f)))
                            .unwrap_or_default();
                        format!(
                            "{{{file}\"line\":{},\"col\":{},\"message\":\"{}\",\"hint\":{}}}",
                            d.span.line,
                            d.span.col,
                            json_escape(&d.message),
                            d.hint
                                .as_deref()
                                .map(|h| format!("\"{}\"", json_escape(h)))
                                .unwrap_or_else(|| "null".to_string())
                        )
                    })
                    .collect();
                println!("{{\"ok\":false,\"stage\":\"check\",\"errors\":[{}]}}", errors.join(","));
            } else {
                eprintln!("{}", render(&diags));
            }
            return Err(1);
        }
    };

    let report = basan_core::fuzz::verify_two_tier(&compiled.checked, verify_all, fuzz_cases);

    if as_json {
        let mut fns_json = Vec::new();
        for f in &report.functions {
            let ce = match &f.counterexample {
                Some(c) => {
                    let inputs: Vec<String> = c
                        .inputs
                        .iter()
                        .map(|(k, v)| {
                            format!("\"{}\":\"{}\"", json_escape(k), json_escape(v))
                        })
                        .collect();
                    let actual = c
                        .actual_return
                        .as_deref()
                        .map(|v| format!("\"{}\"", json_escape(v)))
                        .unwrap_or_else(|| "null".to_string());
                    format!(
                        "{{\"kind\":\"{}\",\"obligation\":\"{}\",\"line\":{},\"col\":{},\"inputs\":{{{}}},\"actual_return\":{actual}}}",
                        json_escape(&c.kind),
                        json_escape(&c.obligation),
                        c.line,
                        c.col,
                        inputs.join(",")
                    )
                }
                None => "null".to_string(),
            };
            let tier = f
                .tier
                .as_deref()
                .map(|t| format!("\"{}\"", json_escape(t)))
                .unwrap_or_else(|| "null".to_string());
            let cases = f
                .cases_checked
                .map(|n| n.to_string())
                .unwrap_or_else(|| "null".to_string());
            let reason = f
                .reason
                .as_deref()
                .map(|r| format!("\"{}\"", json_escape(r)))
                .unwrap_or_else(|| "null".to_string());
            fns_json.push(format!(
                "{{\"name\":\"{}\",\"status\":\"{}\",\"tier\":{tier},\"obligations_checked\":{},\"cases_checked\":{cases},\"counterexample\":{ce},\"reason\":{reason}}}",
                json_escape(&f.name),
                f.status.as_str(),
                f.obligations_checked
            ));
        }
        let ok = !report.has_failures();
        println!("{{\"ok\":{ok},\"functions\":[{}]}}", fns_json.join(","));
    } else if report.functions.is_empty() {
        println!("no contracted functions found in `{path}` (pass `--all` to check no-panic obligations on all pure functions)");
    } else {
        for f in &report.functions {
            let tier_tag = f.tier.as_deref().unwrap_or("verify");
            match f.status {
                basan_core::smt::VerifyStatus::Proved => {
                    println!(
                        "PROVED      {} ({} obligation(s), 0 panics) [{}]",
                        f.name, f.obligations_checked, tier_tag
                    );
                }
                basan_core::smt::VerifyStatus::Checked => {
                    println!(
                        "CHECKED     {} ({} cases, 0 panics) [{}]",
                        f.name,
                        f.cases_checked.unwrap_or(0),
                        tier_tag
                    );
                }
                basan_core::smt::VerifyStatus::Falsified => {
                    println!("FALSIFIED   {} [{}]", f.name, tier_tag);
                    if let Some(ce) = &f.counterexample {
                        let args_str: Vec<String> =
                            ce.inputs.iter().map(|(k, v)| format!("{k} = {v}")).collect();
                        println!(
                            "  line {}:{}  violated {}",
                            ce.line, ce.col, ce.obligation
                        );
                        println!("  counterexample: {}({})", f.name, args_str.join(", "));
                        if let Some(ret) = &ce.actual_return {
                            println!("  actual return:  {ret}");
                        }
                    }
                }
                basan_core::smt::VerifyStatus::Unsupported => {
                    println!(
                        "UNSUPPORTED {} — {}",
                        f.name,
                        f.reason.as_deref().unwrap_or("outside Tier-1/Tier-2 verification")
                    );
                }
                basan_core::smt::VerifyStatus::Error => {
                    println!(
                        "ERROR       {} — {}",
                        f.name,
                        f.reason.as_deref().unwrap_or("unknown verifier error")
                    );
                }
            }
        }
    }

    if report.has_failures() {
        Err(1)
    } else {
        Ok(())
    }
}

fn cmd_emit(path: &str, args: &[String]) -> Result<(), u8> {
    let skip_verify = args.iter().any(|a| a == "--no-verify");
    let debug_asserts = !args.iter().any(|a| a == "--no-debug-asserts");
    let fuzz_cases = flag(args, "--cases")
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(basan_core::fuzz::DEFAULT_FUZZ_CASES);

    let compiled = basan_core::compile_for_verify(Path::new(path)).map_err(|ds| {
        eprintln!("{}", render(&ds));
        1u8
    })?;

    let report = if skip_verify {
        None
    } else {
        let rep = basan_core::fuzz::verify_two_tier(&compiled.checked, false, fuzz_cases);
        if rep.has_failures() {
            for f in &rep.functions {
                if f.status == basan_core::smt::VerifyStatus::Falsified {
                    eprintln!("basan emit: refusing to emit — `{}` failed verification", f.name);
                    if let Some(ce) = &f.counterexample {
                        let args_str: Vec<String> =
                            ce.inputs.iter().map(|(k, v)| format!("{k} = {v}")).collect();
                        eprintln!("  line {}:{}  violated {}", ce.line, ce.col, ce.obligation);
                        eprintln!("  counterexample: {}({})", f.name, args_str.join(", "));
                    }
                } else if f.status == basan_core::smt::VerifyStatus::Error {
                    eprintln!(
                        "basan emit: verification error in `{}`: {}",
                        f.name,
                        f.reason.as_deref().unwrap_or("unknown error")
                    );
                }
            }
            return Err(1);
        }
        Some(rep)
    };

    let rust = basan_core::codegen::emit_library(&compiled.checked, report.as_ref(), debug_asserts);
    if let Some(out_path) = flag(args, "--out") {
        let p = Path::new(&out_path);
        if let Some(parent) = p.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent).map_err(|e| {
                    eprintln!("basan: cannot create {}: {e}", parent.display());
                    1u8
                })?;
            }
        }
        fs::write(p, &rust).map_err(|e| {
            eprintln!("basan: cannot write {}: {e}", p.display());
            1u8
        })?;
        eprintln!("emitted verified Rust module to {}", p.display());
    } else {
        print!("{rust}");
    }
    Ok(())
}

fn cmd_prompt(args: &[String]) -> Result<(), u8> {
    let variant_id = flag(args, "--variant").unwrap_or_else(|| "en".to_string());
    match variant_id.as_str() {
        "zh" => print!("{}", lang::CHEATSHEET_ZH),
        "en" => print!("{}", lang::CHEATSHEET_EN),
        "hy" => print!("{}", lang::CHEATSHEET_HY),
        other => {
            eprintln!("basan: unknown variant `{other}` (expected en, zh or hy)");
            return Err(2);
        }
    }
    Ok(())
}

fn cmd_rust(path: &str) -> Result<(), u8> {
    let out = compile(path)?;
    print!("{}", out.rust);
    Ok(())
}

fn json_escape(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

fn cmd_ir(path: &str) -> Result<(), u8> {
    let out = compile(path)?;
    print!("{}", out.compiled.ir);
    Ok(())
}

fn cmd_fmt(path: &str, args: &[String]) -> Result<(), u8> {
    let variant_id = flag(args, "--variant").unwrap_or_else(|| "en".to_string());
    let Some(variant) = lang::variant(&variant_id) else {
        eprintln!("basan: unknown variant `{variant_id}` (expected en, zh or hy)");
        return Err(2);
    };
    let module = basan_core::parse_file(Path::new(path)).map_err(|ds| {
        eprintln!("{}", render(&ds));
        1
    })?;
    let names = basan_core::project_names(Path::new(path))
        .unwrap_or_else(|_| module.fns.iter().map(|f| f.name.clone()).collect());
    let formatted = render_src::render_source_with_names(&module, variant, &names);
    if args.iter().any(|a| a == "--write") {
        fs::write(path, &formatted).map_err(|e| {
            eprintln!("basan: cannot write `{path}`: {e}");
            1
        })?;
        println!("formatted {path} ({})", variant.id);
    } else {
        print!("{formatted}");
    }
    Ok(())
}

fn cmd_build(path: &str, args: &[String]) -> Result<(), u8> {
    let out = compile(path)?;
    let project = project(path)?;
    let name = crate_name(path, &project);
    let cargo = project
        .manifest
        .clone()
        .unwrap_or_default()
        .cargo_toml(&name);
    let shim = shim_source(&project, !out.compiled.module.externs.is_empty())?;
    let out_dir = flag(args, "--out")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("build").join(&name));
    write_crate(&out_dir, &out.rust, &cargo, shim.as_deref())?;
    println!("wrote Rust crate to {}", out_dir.display());
    println!(
        "  cargo run --manifest-path {}",
        out_dir.join("Cargo.toml").display()
    );
    Ok(())
}

struct Project {
    root: PathBuf,
    manifest: Option<basan_core::manifest::Manifest>,
    shim: Option<PathBuf>,
}

fn project(path: &str) -> Result<Project, u8> {
    let entry = Path::new(path);
    let root = match entry.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.to_path_buf(),
        _ => PathBuf::from("."),
    };
    let manifest = basan_core::manifest::read(&root).map_err(|e| {
        eprintln!("basan: {e}");
        1
    })?;
    let shim_path = root.join("rust").join("shim.rs");
    let shim = if shim_path.exists() {
        Some(shim_path)
    } else {
        None
    };
    Ok(Project {
        root,
        manifest,
        shim,
    })
}

fn crate_name(path: &str, project: &Project) -> String {
    let stem = Path::new(path)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("program");
    let raw = project
        .manifest
        .as_ref()
        .and_then(|m| m.name.as_deref())
        .unwrap_or(stem);
    sanitize_crate_name(raw)
}

fn shim_source(project: &Project, has_externs: bool) -> Result<Option<String>, u8> {
    if !has_externs {
        return Ok(None);
    }
    match &project.shim {
        Some(path) => fs::read_to_string(path).map(Some).map_err(|e| {
            eprintln!("basan: cannot read {}: {e}", path.display());
            1
        }),
        None => {
            eprintln!(
                "basan: `extern fn` needs {}",
                project.root.join("rust").join("shim.rs").display()
            );
            Err(1)
        }
    }
}

fn cmd_run(path: &str, args: &[String]) -> Result<(), u8> {
    let out = compile(path)?;
    let project = project(path)?;
    // Everything after `--` is passed to the program, not to Xuan.
    let program_args: Vec<String> = match args.iter().position(|a| a == "--") {
        Some(i) => args[i + 1..].to_vec(),
        None => Vec::new(),
    };
    let json = args.iter().any(|a| a == "--json");
    let needs_cargo = !out.compiled.module.externs.is_empty()
        || project
            .manifest
            .as_ref()
            .is_some_and(|manifest| manifest.has_deps());
    let exe = if needs_cargo {
        build_with_cargo(&out, &project, path)?
    } else {
        build_with_rustc(&out)?
    };
    run_exe(&exe, &program_args, json)
}

/// Generated Rust is a single dependency-free file, so rustc is both simpler
/// and much faster than Cargo. The binary is cached by source hash.
fn build_with_rustc(out: &CompiledRust) -> Result<PathBuf, u8> {
    let mut hasher = DefaultHasher::new();
    env!("CARGO_PKG_VERSION").hash(&mut hasher);
    "opt-level=3,panic=abort,strip=symbols".hash(&mut hasher);
    out.rust.hash(&mut hasher);
    let slot = env::temp_dir()
        .join("basan-cache")
        .join(format!("{:016x}", hasher.finish()));
    let exe = slot.join(if cfg!(windows) { "program.exe" } else { "program" });
    if exe.exists() {
        return Ok(exe);
    }
    fs::create_dir_all(&slot).map_err(|e| {
        eprintln!("basan: cannot create {}: {e}", slot.display());
        1
    })?;
    let source = slot.join("main.rs");
    fs::write(&source, &out.rust).map_err(|e| {
        eprintln!("basan: cannot write generated Rust: {e}");
        1
    })?;
    let rustc = Command::new("rustc")
        .arg("--edition")
        .arg("2021")
        .arg("-C")
        .arg("opt-level=3")
        .arg("-C")
        .arg("panic=abort")
        .arg("-C")
        .arg("strip=symbols")
        .arg("-o")
        .arg(&exe)
        .arg(&source)
        .output()
        .map_err(|e| {
            eprintln!("basan: failed to run rustc: {e}");
            1
        })?;
    if !rustc.status.success() {
        eprintln!(
            "basan: rustc failed for generated code; source kept at {}",
            source.display()
        );
        eprint!("{}", String::from_utf8_lossy(&rustc.stderr));
        return Err(1);
    }
    Ok(exe)
}

/// Projects with `extern fn` bodies or crate dependencies go through Cargo.
fn build_with_cargo(
    out: &CompiledRust,
    project: &Project,
    path: &str,
) -> Result<PathBuf, u8> {
    let name = crate_name(path, project);
    let shim = shim_source(project, !out.compiled.module.externs.is_empty())?;
    let cargo = project
        .manifest
        .clone()
        .unwrap_or_default()
        .cargo_toml(&name);
    let mut hasher = DefaultHasher::new();
    env!("CARGO_PKG_VERSION").hash(&mut hasher);
    out.rust.hash(&mut hasher);
    cargo.hash(&mut hasher);
    shim.hash(&mut hasher);
    let dir = env::temp_dir()
        .join("xuan-cargo")
        .join(format!("{:016x}", hasher.finish()));
    let exe_name = if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.clone()
    };
    let exe = dir.join("target").join("debug").join(exe_name);
    if exe.exists() {
        return Ok(exe);
    }
    write_crate(&dir, &out.rust, &cargo, shim.as_deref())?;
    let status = Command::new("cargo")
        .arg("build")
        .arg("--quiet")
        .arg("--manifest-path")
        .arg(dir.join("Cargo.toml"))
        .status()
        .map_err(|e| {
            eprintln!("basan: failed to run cargo: {e}");
            1
        })?;
    if !status.success() {
        eprintln!(
            "basan: cargo build failed; crate kept at {}",
            dir.display()
        );
        return Err(1);
    }
    Ok(exe)
}

fn run_exe(exe: &Path, program_args: &[String], json: bool) -> Result<(), u8> {
    if json {
        let output = Command::new(exe)
            .args(program_args)
            .output()
            .map_err(|e| {
                eprintln!("basan: failed to run program: {e}");
                1
            })?;
        println!(
            "{{\"ok\":{},\"exit\":{},\"stdout\":\"{}\",\"stderr\":\"{}\"}}",
            output.status.success(),
            output.status.code().unwrap_or(-1),
            json_escape(&String::from_utf8_lossy(&output.stdout)),
            json_escape(&String::from_utf8_lossy(&output.stderr))
        );
        if output.status.success() {
            Ok(())
        } else {
            Err(output.status.code().unwrap_or(1).clamp(1, 255) as u8)
        }
    } else {
        let status = Command::new(exe)
            .args(program_args)
            .status()
            .map_err(|e| {
                eprintln!("basan: failed to run program: {e}");
                1
            })?;
        if status.success() {
            Ok(())
        } else {
            Err(status.code().unwrap_or(1).clamp(1, 255) as u8)
        }
    }
}

fn cmd_test(path: &str) -> Result<(), u8> {
    let compiled = basan_core::compile_for_tests(Path::new(path)).map_err(|ds| {
        eprintln!("{}", render(&ds));
        1
    })?;
    let tests = basan_core::test_functions(&compiled.module);
    if tests.is_empty() {
        println!("no tests found (a test is a function named `test_*` or `测试_*` with no parameters)");
        return Ok(());
    }
    let rust = basan_core::codegen::emit_tests(&compiled.checked, &tests);
    let project = project(path)?;
    let needs_cargo = !compiled.module.externs.is_empty()
        || project
            .manifest
            .as_ref()
            .is_some_and(|manifest| manifest.has_deps());
    let mut hasher = DefaultHasher::new();
    env!("CARGO_PKG_VERSION").hash(&mut hasher);
    "opt-level=3,strip=symbols".hash(&mut hasher);
    rust.hash(&mut hasher);
    let key = format!("{:016x}", hasher.finish());
    if needs_cargo {
        let name = crate_name(path, &project);
        let shim = shim_source(&project, !compiled.module.externs.is_empty())?;
        let cargo = project
            .manifest
            .clone()
            .unwrap_or_default()
            .cargo_toml(&name);
        let dir = env::temp_dir().join("basan-test-cargo").join(key);
        write_crate(&dir, &rust, &cargo, shim.as_deref())?;
        let status = Command::new("cargo")
            .arg("run")
            .arg("--quiet")
            .arg("--manifest-path")
            .arg(dir.join("Cargo.toml"))
            .status()
            .map_err(|e| {
                eprintln!("basan: failed to run cargo: {e}");
                1
            })?;
        if status.success() {
            Ok(())
        } else {
            Err(status.code().unwrap_or(1).clamp(1, 255) as u8)
        }
    } else {
        let dir = env::temp_dir().join("xuan-test").join(key);
        let exe = dir.join(if cfg!(windows) { "tests.exe" } else { "tests" });
        if !exe.exists() {
            fs::create_dir_all(&dir).map_err(|e| {
                eprintln!("basan: cannot create {}: {e}", dir.display());
                1
            })?;
            let source = dir.join("main.rs");
            fs::write(&source, &rust).map_err(|e| {
                eprintln!("basan: cannot write test source: {e}");
                1
            })?;
            let status = Command::new("rustc")
                .arg("--edition")
                .arg("2021")
                .arg("-C")
                .arg("opt-level=3")
                .arg("-C")
                .arg("strip=symbols")
                .arg("-o")
                .arg(&exe)
                .arg(&source)
                .status()
                .map_err(|e| {
                    eprintln!("basan: failed to run rustc: {e}");
                    1
                })?;
            if !status.success() {
                eprintln!(
                    "basan: rustc failed for tests; source kept at {}",
                    source.display()
                );
                return Err(1);
            }
        }
        let status = Command::new(&exe).status().map_err(|e| {
            eprintln!("basan: failed to run tests: {e}");
            1
        })?;
        if status.success() {
            Ok(())
        } else {
            Err(status.code().unwrap_or(1).clamp(1, 255) as u8)
        }
    }
}

fn write_crate(
    dir: &Path,
    rust: &str,
    cargo: &str,
    shim: Option<&str>,
) -> Result<(), u8> {
    fs::create_dir_all(dir.join("src")).map_err(|e| {
        eprintln!("basan: cannot create {}: {e}", dir.display());
        1
    })?;
    fs::write(dir.join("src").join("main.rs"), rust).map_err(|e| {
        eprintln!("basan: cannot write generated Rust: {e}");
        1
    })?;
    match shim {
        Some(source) => {
            fs::write(dir.join("src").join("shim.rs"), source).map_err(|e| {
                eprintln!("basan: cannot write shim.rs: {e}");
                1
            })?;
        }
        None => {
            // A stale shim from an earlier build would be compiled by `mod shim;`.
            let _ = fs::remove_file(dir.join("src").join("shim.rs"));
        }
    }
    fs::write(dir.join("Cargo.toml"), cargo).map_err(|e| {
        eprintln!("basan: cannot write Cargo.toml: {e}");
        1
    })?;
    Ok(())
}

fn sanitize_crate_name(name: &str) -> String {
    let mut s: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if s.is_empty() || !s.chars().next().unwrap().is_ascii_alphabetic() {
        s.insert(0, 'p');
    }
    s
}

fn flag(args: &[String], name: &str) -> Option<String> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .cloned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_crate_is_standalone() {
        let dir = env::temp_dir().join(format!("xuan-cli-test-{}", std::process::id()));
        let cargo = basan_core::manifest::Manifest::default().cargo_toml("demo");
        write_crate(&dir, "fn main() {}\n", &cargo, None).unwrap();
        let manifest = fs::read_to_string(dir.join("Cargo.toml")).unwrap();
        assert!(manifest.contains("[workspace]"), "{manifest}");
        assert!(dir.join("src/main.rs").exists());
        write_crate(&dir, "fn main() {}\n", &cargo, Some("pub fn x() {}\n")).unwrap();
        assert!(dir.join("src/shim.rs").exists());
        write_crate(&dir, "fn main() {}\n", &cargo, None).unwrap();
        assert!(!dir.join("src/shim.rs").exists());
        let _ = fs::remove_dir_all(&dir);
    }
}
