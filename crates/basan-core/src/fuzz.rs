//! Tier-2 compiled shrinking property fuzzer.
//!
//! Automatically verifies functions outside Tier-1 Z3 (loops, lists, strings,
//! maps, floats, `Result`, recursion, or Z3 `unknown`) by generating a
//! zero-dependency Rust property-testing + shrinking binary, compiling it once
//! via `rustc` with `-C overflow-checks=on` (cached by source hash), and
//! running it against boundary-biased random inputs that satisfy `requires`.

use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet};
use std::env;
use std::fs;
use std::hash::{Hash, Hasher};
use std::process::Command;

use crate::ast::*;
use crate::check::Checked;
use crate::codegen;
use crate::render;
use crate::smt::{self, Counterexample, FnVerifyReport, VerifyReport, VerifyStatus};

pub const DEFAULT_FUZZ_CASES: usize = 2000;

/// Run full two-tier verification: Tier-1 Z3 first, then automatically route
/// any `Unsupported` function to the Tier-2 compiled shrinking property fuzzer.
pub fn verify_two_tier(checked: &Checked, verify_all: bool, fuzz_cases: usize) -> VerifyReport {
    let mut report = smt::verify_module(checked, verify_all);

    let fallback_indices: Vec<(usize, String)> = report
        .functions
        .iter()
        .enumerate()
        .filter(|(_, r)| r.status == VerifyStatus::Unsupported)
        .map(|(i, r)| (i, r.name.clone()))
        .collect();

    if fallback_indices.is_empty() || fuzz_cases == 0 {
        return report;
    }

    let names: Vec<String> = fallback_indices.iter().map(|(_, n)| n.clone()).collect();
    let fuzz_results = fuzz_functions(checked, &names, fuzz_cases);
    for ((idx, _), res) in fallback_indices.into_iter().zip(fuzz_results.into_iter()) {
        report.functions[idx] = res;
    }
    report
}

/// Run the Tier-2 compiled shrinking fuzzer directly on the named functions.
pub fn fuzz_functions(
    checked: &Checked,
    fn_names: &[String],
    cases: usize,
) -> Vec<FnVerifyReport> {
    let mut fn_map: HashMap<&str, &FnDecl> = HashMap::new();
    for f in &checked.module.fns {
        fn_map.insert(f.name.as_str(), f);
    }

    let structs: HashMap<&str, &StructDecl> = checked
        .module
        .structs
        .iter()
        .filter(|s| s.type_params.is_empty())
        .map(|s| (s.name.as_str(), s))
        .collect();
    let enums: HashMap<&str, &EnumDecl> = checked
        .module
        .enums
        .iter()
        .filter(|e| e.type_params.is_empty())
        .map(|e| (e.name.as_str(), e))
        .collect();

    let mut supported: Vec<&FnDecl> = Vec::new();
    let mut pre_results: HashMap<String, FnVerifyReport> = HashMap::new();

    for name in fn_names {
        let Some(&f) = fn_map.get(name.as_str()) else {
            pre_results.insert(
                name.clone(),
                FnVerifyReport {
                    name: name.clone(),
                    status: VerifyStatus::Error,
                    tier: Some("fuzz".to_string()),
                    obligations_checked: 0,
                    cases_checked: None,
                    counterexample: None,
                    reason: Some(format!("function `{name}` not found")),
                },
            );
            continue;
        };
        if let Err(reason) = validate_fuzzable(f, &structs, &enums) {
            pre_results.insert(
                name.clone(),
                FnVerifyReport {
                    name: name.clone(),
                    status: VerifyStatus::Unsupported,
                    tier: Some("fuzz".to_string()),
                    obligations_checked: 0,
                    cases_checked: None,
                    counterexample: None,
                    reason: Some(reason),
                },
            );
        } else {
            supported.push(f);
        }
    }

    let mut fuzz_outputs: HashMap<String, FnVerifyReport> = HashMap::new();
    if !supported.is_empty() {
        let rust_src = emit_fuzz_harness(checked, &supported, &structs, &enums, cases);
        match compile_and_run_fuzz(&rust_src) {
            Ok(stdout) => {
                for line in stdout.lines() {
                    if let Some(rep) = parse_fuzz_line(line) {
                        fuzz_outputs.insert(rep.name.clone(), rep);
                    }
                }
            }
            Err(err) => {
                for f in &supported {
                    fuzz_outputs.insert(
                        f.name.clone(),
                        FnVerifyReport {
                            name: f.name.clone(),
                            status: VerifyStatus::Error,
                            tier: Some("fuzz".to_string()),
                            obligations_checked: 0,
                            cases_checked: None,
                            counterexample: None,
                            reason: Some(err.clone()),
                        },
                    );
                }
            }
        }
    }

    fn_names
        .iter()
        .map(|name| {
            if let Some(r) = pre_results.remove(name) {
                r
            } else if let Some(r) = fuzz_outputs.remove(name) {
                r
            } else {
                FnVerifyReport {
                    name: name.clone(),
                    status: VerifyStatus::Error,
                    tier: Some("fuzz".to_string()),
                    obligations_checked: 0,
                    cases_checked: None,
                    counterexample: None,
                    reason: Some("fuzzer produced no output for function".to_string()),
                }
            }
        })
        .collect()
}

fn validate_fuzzable(
    f: &FnDecl,
    structs: &HashMap<&str, &StructDecl>,
    enums: &HashMap<&str, &EnumDecl>,
) -> Result<(), String> {
    if !f.type_params.is_empty() {
        return Err("generic functions cannot be fuzzed without concrete type arguments".to_string());
    }
    for p in &f.params {
        validate_type(&p.ty, structs, enums, &mut HashSet::new())?;
    }
    Ok(())
}

fn validate_type(
    ty: &Type,
    structs: &HashMap<&str, &StructDecl>,
    enums: &HashMap<&str, &EnumDecl>,
    seen: &mut HashSet<String>,
) -> Result<(), String> {
    match ty {
        Type::Int | Type::Float | Type::Bool | Type::Str => Ok(()),
        Type::List(inner) | Type::Result(inner) => validate_type(inner, structs, enums, seen),
        Type::Map(k, v) => {
            validate_type(k, structs, enums, seen)?;
            validate_type(v, structs, enums, seen)
        }
        Type::Named(name) => {
            if !seen.insert(name.clone()) {
                return Ok(());
            }
            if let Some(s) = structs.get(name.as_str()) {
                for field in &s.fields {
                    validate_type(&field.ty, structs, enums, seen)?;
                }
                Ok(())
            } else if let Some(e) = enums.get(name.as_str()) {
                if e.variants.is_empty() {
                    return Err(format!("empty enum `{name}` cannot be generated"));
                }
                for v in &e.variants {
                    for p in &v.payload {
                        validate_type(p, structs, enums, seen)?;
                    }
                }
                Ok(())
            } else {
                Err(format!("type `{name}` is not supported by Tier-2 fuzzer"))
            }
        }
        other => Err(format!("type `{other}` is not supported by Tier-2 fuzzer")),
    }
}

fn emit_fuzz_harness(
    checked: &Checked,
    targets: &[&FnDecl],
    structs: &HashMap<&str, &StructDecl>,
    enums: &HashMap<&str, &EnumDecl>,
    cases: usize,
) -> String {
    let mut out = codegen::emit_module_body(checked);
    out.push_str(FUZZ_RUNTIME);

    // Emit generators and shrinkers for all non-generic structs and enums.
    for s in structs.values() {
        let s_ident = codegen::ident(&s.name);
        out.push_str(&format!(
            "fn __fuzz_gen_type_{s_ident}(rng: &mut __FuzzRng) -> {s_ident} {{\n    {s_ident} {{\n"
        ));
        for field in &s.fields {
            let f_ident = codegen::ident(&field.name);
            out.push_str(&format!(
                "        {f_ident}: {},\n",
                gen_expr(&field.ty)
            ));
        }
        out.push_str("    }\n}\n\n");

        out.push_str(&format!(
            "fn __fuzz_shrink_type_{s_ident}(v: &{s_ident}) -> Vec<{s_ident}> {{\n    let mut out = Vec::new();\n"
        ));
        for field in &s.fields {
            let f_ident = codegen::ident(&field.name);
            out.push_str(&format!(
                "    for c in {} {{\n        let mut n = v.clone();\n        n.{f_ident} = c;\n        out.push(n);\n    }}\n",
                shrink_expr(&field.ty, &format!("&v.{f_ident}"))
            ));
        }
        out.push_str("    out\n}\n\n");
    }

    for e in enums.values() {
        let e_ident = codegen::ident(&e.name);
        let n = e.variants.len();
        out.push_str(&format!(
            "fn __fuzz_gen_type_{e_ident}(rng: &mut __FuzzRng) -> {e_ident} {{\n    match (rng.next_u64() as usize) % {n} {{\n"
        ));
        for (i, v) in e.variants.iter().enumerate() {
            let v_ident = codegen::ident(&v.name);
            let arm = if i + 1 == n {
                "_".to_string()
            } else {
                i.to_string()
            };
            if v.payload.is_empty() {
                out.push_str(&format!("        {arm} => {e_ident}::{v_ident},\n"));
            } else {
                let args: Vec<String> = v.payload.iter().map(gen_expr).collect();
                out.push_str(&format!(
                    "        {arm} => {e_ident}::{v_ident}({}),\n",
                    args.join(", ")
                ));
            }
        }
        out.push_str("    }\n}\n\n");

        // Shrinker: shrink payload fields and also try the first unit variant if one exists.
        let unit_variant = e
            .variants
            .iter()
            .find(|v| v.payload.is_empty())
            .map(|v| format!("{e_ident}::{}", codegen::ident(&v.name)));

        out.push_str(&format!(
            "fn __fuzz_shrink_type_{e_ident}(v: &{e_ident}) -> Vec<{e_ident}> {{\n    let mut out = Vec::new();\n    match v {{\n"
        ));
        for v in &e.variants {
            let v_ident = codegen::ident(&v.name);
            if v.payload.is_empty() {
                out.push_str(&format!("        {e_ident}::{v_ident} => {{}}\n"));
            } else {
                let binds: Vec<String> = (0..v.payload.len()).map(|i| format!("__f{i}")).collect();
                out.push_str(&format!(
                    "        {e_ident}::{v_ident}({}) => {{\n",
                    binds.join(", ")
                ));
                if let Some(ref uv) = unit_variant {
                    out.push_str(&format!("            out.push({uv});\n"));
                }
                for (i, ty) in v.payload.iter().enumerate() {
                    let mut ctor_args = Vec::new();
                    for j in 0..v.payload.len() {
                        if i == j {
                            ctor_args.push("c".to_string());
                        } else {
                            ctor_args.push(format!("__f{j}.clone()"));
                        }
                    }
                    out.push_str(&format!(
                        "            for c in {} {{\n                out.push({e_ident}::{v_ident}({}));\n            }}\n",
                        shrink_expr(ty, &format!("__f{i}")),
                        ctor_args.join(", ")
                    ));
                }
                out.push_str("        }\n");
            }
        }
        out.push_str("    }\n    out\n}\n\n");
    }

    // Emit a dedicated runner function for each target function.
    for (idx, f) in targets.iter().enumerate() {
        emit_fn_fuzzer(&mut out, checked, f, idx, cases);
    }

    out.push_str("fn main() {\n");
    for (idx, _) in targets.iter().enumerate() {
        out.push_str(&format!("    __fuzz_run_{idx}();\n"));
    }
    out.push_str("}\n");
    out
}

fn emit_fn_fuzzer(
    out: &mut String,
    checked: &Checked,
    f: &FnDecl,
    idx: usize,
    cases: usize,
) {
    let fn_ident = codegen::ident(&f.name);
    let args_struct = format!("__FuzzArgs_{idx}");

    // Bundle parameters into a Clone+Debug struct for clean shrinking.
    out.push_str("#[derive(Clone, Debug)]\n");
    out.push_str(&format!("struct {args_struct} {{\n"));
    for p in &f.params {
        out.push_str(&format!(
            "    {}: {},\n",
            codegen::ident(&p.name),
            codegen::rust_type(&p.ty)
        ));
    }
    out.push_str("}\n\n");

    // Precondition checker.
    out.push_str(&format!(
        "fn __fuzz_pre_{idx}(__a: &{args_struct}) -> bool {{\n"
    ));
    for p in &f.params {
        let pi = codegen::ident(&p.name);
        out.push_str(&format!("    let {pi} = __a.{pi}.clone();\n"));
    }
    if f.requires.is_empty() {
        out.push_str("    true\n");
    } else {
        out.push_str("    std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {\n");
        for req in &f.requires {
            let cond = codegen::expr(checked, req);
            out.push_str(&format!("        if !({cond}) {{ return false; }}\n"));
        }
        out.push_str("        true\n    })).unwrap_or(false)\n");
    }
    out.push_str("}\n\n");

    // Case checker: returns None if passed, Some((kind, line, col, obligation, actual_return)) on failure.
    out.push_str(&format!(
        "fn __fuzz_check_{idx}(__a: &{args_struct}) -> Option<(&'static str, u32, u32, String, Option<String>)> {{\n"
    ));
    for p in &f.params {
        let pi = codegen::ident(&p.name);
        out.push_str(&format!("    let {pi} = __a.{pi}.clone();\n"));
    }
    let call_args: Vec<String> = f
        .params
        .iter()
        .map(|p| format!("{}.clone()", codegen::ident(&p.name)))
        .collect();
    out.push_str(&format!(
        "    let __res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {fn_ident}({})));\n",
        call_args.join(", ")
    ));
    out.push_str(&format!(
        "    let __val = match __res {{\n        Ok(v) => v,\n        Err(payload) => {{\n            let msg = __fuzz_panic_msg(payload);\n            let kind = __fuzz_panic_kind(&msg);\n            return Some((kind, {}, {}, msg, None));\n        }}\n    }};\n",
        f.span.line, f.span.col
    ));

    if !f.ensures.is_empty() {
        if !matches!(f.ret, Type::Unit) {
            out.push_str("    let result = __val.clone();\n");
        }
        for ens in &f.ensures {
            let cond = codegen::expr(checked, ens);
            let label = codegen::escape_string(&format!(
                "postcondition `{}`",
                render::render_expr_en(ens)
            ));
            let actual_expr = if matches!(f.ret, Type::Unit) {
                "None".to_string()
            } else {
                "Some(format!(\"{:?}\", __val))".to_string()
            };
            out.push_str(&format!(
                "    let __ens_ok = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| ({cond})));\n"
            ));
            out.push_str(&format!(
                "    match __ens_ok {{\n        Ok(true) => {{}}\n        Ok(false) => return Some((\"postcondition\", {}, {}, \"{label}\".to_string(), {actual_expr})),\n        Err(payload) => return Some((\"panic\", {}, {}, __fuzz_panic_msg(payload), None)),\n    }}\n",
                ens.span.line, ens.span.col, ens.span.line, ens.span.col
            ));
        }
    }
    out.push_str("    None\n}\n\n");

    // Shrinker for args struct.
    out.push_str(&format!(
        "fn __fuzz_shrink_{idx}(__a: &{args_struct}) -> Vec<{args_struct}> {{\n    let mut out = Vec::new();\n"
    ));
    for p in &f.params {
        let pi = codegen::ident(&p.name);
        out.push_str(&format!(
            "    for c in {} {{\n        let mut n = __a.clone();\n        n.{pi} = c;\n        out.push(n);\n    }}\n",
            shrink_expr(&p.ty, &format!("&__a.{pi}"))
        ));
    }
    out.push_str("    out\n}\n\n");

    // Runner loop: draw up to `cases * 25` candidates to test `cases` valid inputs.
    let max_draws = cases.saturating_mul(25).max(1000);
    let escaped_name = codegen::escape_string(&f.name);
    out.push_str(&format!("fn __fuzz_run_{idx}() {{\n"));
    out.push_str(&format!(
        "    let mut __rng_state = __FuzzRng::new(0x9e3779b97f4a7c15u64 ^ ({idx} as u64).wrapping_mul(0x517cc1b727220a95));\n    let rng = &mut __rng_state;\n"
    ));
    out.push_str("    let mut tested: usize = 0;\n");
    out.push_str(&format!("    for _ in 0..{max_draws} {{\n"));
    out.push_str(&format!("        if tested >= {cases} {{ break; }}\n"));
    out.push_str(&format!("        let mut args = {args_struct} {{\n"));
    for p in &f.params {
        out.push_str(&format!(
            "            {}: {},\n",
            codegen::ident(&p.name),
            gen_expr(&p.ty)
        ));
    }
    out.push_str("        };\n");
    out.push_str(&format!(
        "        if !__fuzz_pre_{idx}(&args) {{ continue; }}\n"
    ));
    out.push_str("        tested += 1;\n");
    out.push_str(&format!(
        "        if let Some(mut fail) = __fuzz_check_{idx}(&args) {{\n"
    ));
    // Greedy shrinking loop (up to 128 rounds).
    out.push_str("            for _ in 0..128 {\n");
    out.push_str("                let mut improved = false;\n");
    out.push_str(&format!(
        "                for cand in __fuzz_shrink_{idx}(&args) {{\n"
    ));
    out.push_str(&format!(
        "                    if !__fuzz_pre_{idx}(&cand) {{ continue; }}\n"
    ));
    out.push_str(&format!(
        "                    if let Some(nf) = __fuzz_check_{idx}(&cand) {{\n"
    ));
    out.push_str("                        args = cand;\n");
    out.push_str("                        fail = nf;\n");
    out.push_str("                        improved = true;\n");
    out.push_str("                        break;\n");
    out.push_str("                    }\n");
    out.push_str("                }\n");
    out.push_str("                if !improved { break; }\n");
    out.push_str("            }\n");
    // Format inputs as `name=debug\x1fname2=debug2`.
    out.push_str("            let mut inputs = Vec::<String>::new();\n");
    for p in &f.params {
        let pname = codegen::escape_string(&p.name);
        let pi = codegen::ident(&p.name);
        out.push_str(&format!(
            "            inputs.push(format!(\"{pname}={{}}\", __fuzz_clean(&format!(\"{{:?}}\", args.{pi}))));\n"
        ));
    }
    out.push_str("            let actual = fail.4.map(|s| __fuzz_clean(&s)).unwrap_or_default();\n");
    out.push_str(&format!(
        "            println!(\"FALSIFIED\\t{escaped_name}\\t{{}}\\t{{}}\\t{{}}\\t{{}}\\t{{}}\\t{{}}\\t{{}}\", tested, fail.0, fail.1, fail.2, __fuzz_clean(&fail.3), inputs.join(\"\\x1f\"), actual);\n"
    ));
    out.push_str("            return;\n");
    out.push_str("        }\n");
    out.push_str("    }\n");
    out.push_str(&format!(
        "    if tested == 0 {{\n        println!(\"UNSUPPORTED\\t{escaped_name}\\t0 inputs satisfied `requires` after {max_draws} draws\");\n    }} else {{\n        println!(\"CHECKED\\t{escaped_name}\\t{{}}\", tested);\n    }}\n"
    ));
    out.push_str("}\n\n");
}

fn gen_expr(ty: &Type) -> String {
    match ty {
        Type::Int => "__fuzz_gen_int(rng)".to_string(),
        Type::Float => "__fuzz_gen_float(rng)".to_string(),
        Type::Bool => "__fuzz_gen_bool(rng)".to_string(),
        Type::Str => "__fuzz_gen_string(rng)".to_string(),
        Type::List(inner) => format!(
            "__fuzz_gen_list(rng, |rng| {})",
            gen_expr(inner)
        ),
        Type::Map(k, v) => format!(
            "__fuzz_gen_map(rng, |rng| {}, |rng| {})",
            gen_expr(k),
            gen_expr(v)
        ),
        Type::Result(inner) => format!(
            "__fuzz_gen_result(rng, |rng| {})",
            gen_expr(inner)
        ),
        Type::Named(name) => {
            // Note: callers only pass valid structs or enums; distinguish via helper macro/fn naming.
            // We emit both struct and enum helpers with distinct prefixes, so we check in `gen_expr_ctx`?
            // Simpler: use one unified helper name `__fuzz_gen_type_<ident>`!
            format!("__fuzz_gen_type_{}(rng)", codegen::ident(name))
        }
        _ => unreachable!(),
    }
}

fn shrink_expr(ty: &Type, val: &str) -> String {
    match ty {
        Type::Int => format!("__fuzz_shrink_int(*({val}))"),
        Type::Float => format!("__fuzz_shrink_float(*({val}))"),
        Type::Bool => format!("__fuzz_shrink_bool(*({val}))"),
        Type::Str => format!("__fuzz_shrink_string({val})"),
        Type::List(inner) => format!(
            "__fuzz_shrink_list({val}, |__x| {})",
            shrink_expr(inner, "__x")
        ),
        Type::Map(_k, v) => format!(
            "__fuzz_shrink_map({val}, |__x| {})",
            shrink_expr(v, "__x")
        ),
        Type::Result(inner) => format!(
            "__fuzz_shrink_result({val}, |__x| {})",
            shrink_expr(inner, "__x")
        ),
        Type::Named(name) => format!("__fuzz_shrink_type_{}({val})", codegen::ident(name)),
        _ => unreachable!(),
    }
}

fn compile_and_run_fuzz(rust_src: &str) -> Result<String, String> {
    let mut hasher = DefaultHasher::new();
    env!("CARGO_PKG_VERSION").hash(&mut hasher);
    "fuzz-v1,opt-level=2,overflow-checks=on".hash(&mut hasher);
    rust_src.hash(&mut hasher);

    let slot = env::temp_dir()
        .join("basan-cache")
        .join(format!("fuzz-{:016x}", hasher.finish()));
    let exe = slot.join(if cfg!(windows) { "fuzz.exe" } else { "fuzz" });

    if !exe.exists() {
        fs::create_dir_all(&slot)
            .map_err(|e| format!("cannot create fuzz cache {}: {e}", slot.display()))?;
        let src_path = slot.join("fuzz.rs");
        fs::write(&src_path, rust_src)
            .map_err(|e| format!("cannot write fuzz harness: {e}"))?;
        let out = Command::new("rustc")
            .arg("--edition")
            .arg("2021")
            .arg("-C")
            .arg("opt-level=2")
            .arg("-C")
            .arg("overflow-checks=on")
            .arg(&src_path)
            .arg("-o")
            .arg(&exe)
            .output()
            .map_err(|e| format!("cannot launch `rustc` for Tier-2 fuzzer: {e}"))?;
        if !out.status.success() {
            let stderr = String::from_utf8_lossy(&out.stderr);
            return Err(format!("rustc failed to compile fuzz harness: {}", stderr.trim()));
        }
    }

    let run = Command::new(&exe)
        .output()
        .map_err(|e| format!("failed to run fuzz binary: {e}"))?;
    Ok(String::from_utf8_lossy(&run.stdout).into_owned())
}

fn parse_fuzz_line(line: &str) -> Option<FnVerifyReport> {
    let parts: Vec<&str> = line.split('\t').collect();
    match parts.first().copied()? {
        "CHECKED" if parts.len() >= 3 => {
            let name = parts[1].to_string();
            let cases = parts[2].parse::<usize>().unwrap_or(0);
            Some(FnVerifyReport {
                name,
                status: VerifyStatus::Checked,
                tier: Some("fuzz".to_string()),
                obligations_checked: 0,
                cases_checked: Some(cases),
                counterexample: None,
                reason: None,
            })
        }
        "FALSIFIED" if parts.len() >= 9 => {
            let name = parts[1].to_string();
            let cases = parts[2].parse::<usize>().unwrap_or(1);
            let kind = parts[3].to_string();
            let line_no = parts[4].parse::<u32>().unwrap_or(1);
            let col_no = parts[5].parse::<u32>().unwrap_or(1);
            let obligation = parts[6].to_string();
            let inputs: Vec<(String, String)> = if parts[7].is_empty() {
                Vec::new()
            } else {
                parts[7]
                    .split('\x1f')
                    .filter_map(|pair| {
                        let (k, v) = pair.split_once('=')?;
                        Some((k.to_string(), v.to_string()))
                    })
                    .collect()
            };
            let actual_return = if parts[8].is_empty() {
                None
            } else {
                Some(parts[8].to_string())
            };
            Some(FnVerifyReport {
                name,
                status: VerifyStatus::Falsified,
                tier: Some("fuzz".to_string()),
                obligations_checked: 1,
                cases_checked: Some(cases),
                counterexample: Some(Counterexample {
                    kind,
                    obligation,
                    line: line_no,
                    col: col_no,
                    inputs,
                    actual_return,
                }),
                reason: None,
            })
        }
        "UNSUPPORTED" if parts.len() >= 3 => Some(FnVerifyReport {
            name: parts[1].to_string(),
            status: VerifyStatus::Unsupported,
            tier: Some("fuzz".to_string()),
            obligations_checked: 0,
            cases_checked: Some(0),
            counterexample: None,
            reason: Some(parts[2].to_string()),
        }),
        _ => None,
    }
}

const FUZZ_RUNTIME: &str = r#"
// === Xuan Tier-2 Shrinking Property Fuzzer Runtime ===
struct __FuzzRng(u64);

impl __FuzzRng {
    fn new(seed: u64) -> Self { Self(seed) }
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^ (z >> 31)
    }
    fn range(&mut self, lo: i64, hi: i64) -> i64 {
        if hi <= lo { return lo; }
        let span = (hi as i128 - lo as i128 + 1) as u128;
        lo.wrapping_add((self.next_u64() as u128 % span) as i64)
    }
}

fn __fuzz_gen_int(rng: &mut __FuzzRng) -> i64 {
    const EDGE: [i64; 14] = [0, 1, -1, 2, -2, 3, -3, 10, -10, 100, -100, 1000, i64::MAX, i64::MIN];
    let r = rng.next_u64() % 100;
    if r < 22 {
        EDGE[(rng.next_u64() as usize) % EDGE.len()]
    } else if r < 65 {
        rng.range(-20, 20)
    } else if r < 90 {
        rng.range(-1000, 1000)
    } else {
        rng.next_u64() as i64
    }
}

fn __fuzz_shrink_int(x: i64) -> Vec<i64> {
    let mut out = Vec::new();
    if x == 0 { return out; }
    out.push(0);
    if x < 0 && x != i64::MIN {
        out.push(-x);
    }
    let half = x / 2;
    if half != x && half != 0 {
        out.push(half);
    }
    let step = if x > 0 { x - 1 } else { x + 1 };
    if step != x && step != 0 && step != half {
        out.push(step);
    }
    out
}

fn __fuzz_gen_bool(rng: &mut __FuzzRng) -> bool {
    (rng.next_u64() & 1) == 1
}

fn __fuzz_shrink_bool(b: bool) -> Vec<bool> {
    if b { vec![false] } else { Vec::new() }
}

fn __fuzz_gen_float(rng: &mut __FuzzRng) -> f64 {
    const EDGE: [f64; 8] = [0.0, 1.0, -1.0, 0.5, -0.5, 2.0, 100.0, -100.0];
    if rng.next_u64() % 4 == 0 {
        EDGE[(rng.next_u64() as usize) % EDGE.len()]
    } else {
        (rng.range(-10000, 10000) as f64) / 100.0
    }
}

fn __fuzz_shrink_float(x: f64) -> Vec<f64> {
    if x == 0.0 || !x.is_finite() { return Vec::new(); }
    let mut out = vec![0.0];
    let t = x.trunc();
    if t != x && t != 0.0 { out.push(t); }
    let h = x / 2.0;
    if h != x && h != 0.0 { out.push(h); }
    out
}

fn __fuzz_gen_string(rng: &mut __FuzzRng) -> String {
    const EDGE: [&str; 6] = ["", "a", "ab", " ", "0", "hello"];
    if rng.next_u64() % 5 == 0 {
        return EDGE[(rng.next_u64() as usize) % EDGE.len()].to_string();
    }
    let len = (rng.next_u64() % 12) as usize;
    const ALPHA: &[u8] = b"abcxyz012 _-";
    let mut s = String::with_capacity(len);
    for _ in 0..len {
        s.push(ALPHA[(rng.next_u64() as usize) % ALPHA.len()] as char);
    }
    s
}

fn __fuzz_shrink_string(s: &String) -> Vec<String> {
    let mut out = Vec::new();
    if s.is_empty() { return out; }
    out.push(String::new());
    let chars: Vec<char> = s.chars().collect();
    if chars.len() > 1 {
        let mid = chars.len() / 2;
        out.push(chars[..mid].iter().collect());
        out.push(chars[mid..].iter().collect());
        for i in 0..chars.len().min(6) {
            let mut c = chars.clone();
            c.remove(i);
            out.push(c.into_iter().collect());
        }
    }
    out
}

fn __fuzz_gen_list<T, F: Fn(&mut __FuzzRng) -> T>(rng: &mut __FuzzRng, gen: F) -> Vec<T> {
    let r = rng.next_u64() % 10;
    let len = if r == 0 { 0 } else if r <= 2 { 1 } else { (rng.next_u64() % 10) as usize };
    let mut v = Vec::with_capacity(len);
    for _ in 0..len {
        v.push(gen(rng));
    }
    v
}

fn __fuzz_shrink_list<T: Clone, F: Fn(&T) -> Vec<T>>(v: &Vec<T>, shrink: F) -> Vec<Vec<T>> {
    let mut out = Vec::new();
    if v.is_empty() { return out; }
    out.push(Vec::new());
    if v.len() > 1 {
        let mid = v.len() / 2;
        out.push(v[..mid].to_vec());
        out.push(v[mid..].to_vec());
        for i in 0..v.len().min(8) {
            let mut c = v.clone();
            c.remove(i);
            out.push(c);
        }
    }
    for i in 0..v.len().min(6) {
        for cand in shrink(&v[i]) {
            let mut c = v.clone();
            c[i] = cand;
            out.push(c);
        }
    }
    out
}

fn __fuzz_gen_map<K: Ord, V, FK: Fn(&mut __FuzzRng) -> K, FV: Fn(&mut __FuzzRng) -> V>(
    rng: &mut __FuzzRng,
    gk: FK,
    gv: FV,
) -> std::collections::BTreeMap<K, V> {
    let len = if rng.next_u64() % 5 == 0 { 0 } else { (rng.next_u64() % 6) as usize };
    let mut m = std::collections::BTreeMap::new();
    for _ in 0..len {
        m.insert(gk(rng), gv(rng));
    }
    m
}

fn __fuzz_shrink_map<K: Ord + Clone, V: Clone, FV: Fn(&V) -> Vec<V>>(
    m: &std::collections::BTreeMap<K, V>,
    shrink_v: FV,
) -> Vec<std::collections::BTreeMap<K, V>> {
    let mut out = Vec::new();
    if m.is_empty() { return out; }
    out.push(std::collections::BTreeMap::new());
    for k in m.keys().take(6) {
        let mut c = m.clone();
        c.remove(k);
        out.push(c);
    }
    for (k, v) in m.iter().take(4) {
        for cand in shrink_v(v) {
            let mut c = m.clone();
            c.insert(k.clone(), cand);
            out.push(c);
        }
    }
    out
}

fn __fuzz_gen_result<T, F: Fn(&mut __FuzzRng) -> T>(rng: &mut __FuzzRng, gen: F) -> Result<T, String> {
    if rng.next_u64() % 4 == 0 {
        Err(__fuzz_gen_string(rng))
    } else {
        Ok(gen(rng))
    }
}

fn __fuzz_shrink_result<T: Clone, F: Fn(&T) -> Vec<T>>(r: &Result<T, String>, shrink: F) -> Vec<Result<T, String>> {
    match r {
        Ok(v) => shrink(v).into_iter().map(Ok).collect(),
        Err(s) => __fuzz_shrink_string(s).into_iter().map(Err).collect(),
    }
}

fn __fuzz_panic_msg(payload: Box<dyn std::any::Any + Send>) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        s.to_string()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "runtime panic".to_string()
    }
}

fn __fuzz_panic_kind(msg: &str) -> &'static str {
    let lower = msg.to_ascii_lowercase();
    if lower.contains("divide by zero") || lower.contains("remainder of zero") {
        "division_by_zero"
    } else if lower.contains("overflow") {
        "overflow"
    } else if lower.contains("index out of bounds") {
        "index_out_of_bounds"
    } else if lower.contains("assertion") {
        "assertion"
    } else {
        "panic"
    }
}

fn __fuzz_clean(s: &str) -> String {
    s.replace(['\t', '\n', '\r'], " ")
}
"#;
