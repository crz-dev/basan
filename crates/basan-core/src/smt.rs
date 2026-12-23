//! Tier-1 SMT-LIB2 formal verification backed by Z3.
//!
//! Lowers pure Xuan functions (`int`, `bool`, non-generic structs and enums,
//! branching, `let`/`set`, `match`, and calls to pure helper functions) into
//! SMT-LIB2, checks automatic no-panic obligations (division/modulo by zero,
//! `i64` arithmetic overflow, `assert`) and `ensures` postconditions under the
//! function's `requires` preconditions, and extracts concrete counterexamples
//! from Z3's model when any obligation fails.

use std::collections::{HashMap, HashSet};
use std::env;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use crate::ast::*;
use crate::check::Checked;
use crate::diag::Span;
use crate::lang;
use crate::render;

const I64_MIN_SMT: &str = "(- 9223372036854775808)";
const I64_MAX_SMT: &str = "9223372036854775807";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VerifyStatus {
    /// Mathematically proved across all inputs by Tier-1 Z3.
    Proved,
    /// Passed Tier-2 compiled property fuzzing across `cases_checked` inputs.
    Checked,
    /// Counterexample found by Tier-1 Z3 or Tier-2 shrinking fuzzer.
    Falsified,
    /// Outside both Tier-1 and Tier-2 verification fragments.
    Unsupported,
    /// Solver or compiler error.
    Error,
}

impl VerifyStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            VerifyStatus::Proved => "proved",
            VerifyStatus::Checked => "checked",
            VerifyStatus::Falsified => "falsified",
            VerifyStatus::Unsupported => "unsupported",
            VerifyStatus::Error => "error",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Counterexample {
    pub kind: String,
    pub obligation: String,
    pub line: u32,
    pub col: u32,
    pub inputs: Vec<(String, String)>,
    pub actual_return: Option<String>,
}

#[derive(Clone, Debug)]
pub struct FnVerifyReport {
    pub name: String,
    pub status: VerifyStatus,
    /// Which verification tier produced this result: `"z3"` or `"fuzz"`.
    pub tier: Option<String>,
    pub obligations_checked: usize,
    pub cases_checked: Option<usize>,
    pub counterexample: Option<Counterexample>,
    pub reason: Option<String>,
}

#[derive(Clone, Debug)]
pub struct VerifyReport {
    pub functions: Vec<FnVerifyReport>,
}

impl VerifyReport {
    pub fn all_ok(&self) -> bool {
        self.functions
            .iter()
            .all(|f| matches!(f.status, VerifyStatus::Proved | VerifyStatus::Checked))
    }

    pub fn has_failures(&self) -> bool {
        self.functions
            .iter()
            .any(|f| matches!(f.status, VerifyStatus::Falsified | VerifyStatus::Error))
    }
}

/// Verify all contracted functions in a checked module (or all non-`main`
/// functions if `verify_all` is true).
pub fn verify_module(checked: &Checked, verify_all: bool) -> VerifyReport {
    let targets: Vec<&FnDecl> = checked
        .module
        .fns
        .iter()
        .filter(|f| {
            if f.name == "main" {
                return false;
            }
            verify_all || !f.requires.is_empty() || !f.ensures.is_empty()
        })
        .collect();

    let mut reports = Vec::with_capacity(targets.len());
    for f in targets {
        reports.push(verify_fn(checked, f));
    }
    VerifyReport { functions: reports }
}

/// Verify a single top-level function using Z3.
pub fn verify_fn(checked: &Checked, f: &FnDecl) -> FnVerifyReport {
    if !f.type_params.is_empty() {
        return FnVerifyReport {
            name: f.name.clone(),
            status: VerifyStatus::Unsupported,
            tier: Some("z3".to_string()),
            obligations_checked: 0,
            cases_checked: None,
            counterexample: None,
            reason: Some("generic functions are not supported by Tier-1 Z3 yet".to_string()),
        };
    }

    let mut encoder = match Encoder::new(checked, f) {
        Ok(enc) => enc,
        Err(reason) => {
            return FnVerifyReport {
                name: f.name.clone(),
                status: VerifyStatus::Unsupported,
                tier: Some("z3".to_string()),
                obligations_checked: 0,
                cases_checked: None,
                counterexample: None,
                reason: Some(reason),
            };
        }
    };

    if let Err(reason) = encoder.encode_function(f) {
        return FnVerifyReport {
            name: f.name.clone(),
            status: VerifyStatus::Unsupported,
            tier: Some("z3".to_string()),
            obligations_checked: 0,
            cases_checked: None,
            counterexample: None,
            reason: Some(reason),
        };
    }

    let script = encoder.build_smt_script(f);
    let output = match run_z3(&script) {
        Ok(out) => out,
        Err(err) => {
            return FnVerifyReport {
                name: f.name.clone(),
                status: VerifyStatus::Error,
                tier: Some("z3".to_string()),
                obligations_checked: 0,
                cases_checked: None,
                counterexample: None,
                reason: Some(err),
            };
        }
    };

    interpret_z3_output(f, &encoder, &output)
}

#[derive(Clone, Debug)]
struct Obligation {
    kind: String,
    label: String,
    span: Span,
    cond_smt: String,
}

struct Encoder<'a> {
    checked: &'a Checked,
    structs: HashMap<String, &'a StructDecl>,
    enums: HashMap<String, &'a EnumDecl>,
    fns: HashMap<String, &'a FnDecl>,
    /// Named SMT-LIB2 let/const definitions emitted in order.
    decls: Vec<String>,
    /// Assertions (input i64 bounds + `requires` preconditions).
    assumptions: Vec<String>,
    /// Proof obligations checked one-by-one via push/pop.
    obligations: Vec<Obligation>,
    /// Current symbolic variable bindings.
    env: HashMap<String, String>,
    /// Symbolic return value expression (if return type != Unit).
    return_expr: Option<String>,
    /// Path condition under which execution has already returned.
    returned_cond: String,
    /// Active call stack for cycle detection when inlining helpers.
    call_stack: HashSet<String>,
    next_tmp: u32,
}

impl<'a> Encoder<'a> {
    fn new(checked: &'a Checked, f: &FnDecl) -> Result<Self, String> {
        let mut structs = HashMap::new();
        for s in &checked.module.structs {
            if s.type_params.is_empty() {
                structs.insert(s.name.clone(), s);
            }
        }
        let mut enums = HashMap::new();
        for e in &checked.module.enums {
            if e.type_params.is_empty() {
                enums.insert(e.name.clone(), e);
            }
        }
        let mut fns = HashMap::new();
        for func in &checked.module.fns {
            fns.insert(func.name.clone(), func);
        }

        let enc = Encoder {
            checked,
            structs,
            enums,
            fns,
            decls: Vec::new(),
            assumptions: Vec::new(),
            obligations: Vec::new(),
            env: HashMap::new(),
            return_expr: None,
            returned_cond: "false".to_string(),
            call_stack: HashSet::new(),
            next_tmp: 0,
        };

        // Validate parameter and return types are in the SMT fragment.
        for p in &f.params {
            enc.smt_sort(&p.ty)?;
        }
        if !matches!(f.ret, Type::Unit) {
            enc.smt_sort(&f.ret)?;
        }

        Ok(enc)
    }

    fn fresh(&mut self, prefix: &str) -> String {
        let id = self.next_tmp;
        self.next_tmp += 1;
        format!("__{prefix}_{id}")
    }

    fn smt_sort(&self, ty: &Type) -> Result<String, String> {
        match ty {
            Type::Int => Ok("Int".to_string()),
            Type::Bool => Ok("Bool".to_string()),
            Type::Named(name) => {
                if let Some(s) = self.structs.get(name) {
                    for field in &s.fields {
                        self.smt_sort(&field.ty)?;
                    }
                    Ok(smt_type_name(name))
                } else if let Some(e) = self.enums.get(name) {
                    for v in &e.variants {
                        for p in &v.payload {
                            self.smt_sort(p)?;
                        }
                    }
                    Ok(smt_type_name(name))
                } else {
                    Err(format!("type `{name}` is not supported by Tier-1 Z3"))
                }
            }
            other => Err(format!(
                "type `{other}` is not supported by Tier-1 Z3 yet (will use Tier-2 fuzzer)"
            )),
        }
    }

    /// Emit `(assert ...)` constraints bounding every `i64` scalar inside a
    /// parameter (including inside structs/enums) to `[i64::MIN, i64::MAX]`.
    fn emit_i64_bounds(&mut self, expr: &str, ty: &Type) -> Result<(), String> {
        match ty {
            Type::Int => {
                self.assumptions.push(format!(
                    "(and (>= {expr} {I64_MIN_SMT}) (<= {expr} {I64_MAX_SMT}))"
                ));
            }
            Type::Named(name) => {
                if let Some(s) = self.structs.get(name).copied() {
                    let fields: Vec<(String, Type)> = s
                        .fields
                        .iter()
                        .map(|f| (f.name.clone(), f.ty.clone()))
                        .collect();
                    for (fname, fty) in fields {
                        let acc = format!("({} {expr})", smt_field_accessor(name, &fname));
                        self.emit_i64_bounds(&acc, &fty)?;
                    }
                } else if let Some(e) = self.enums.get(name).copied() {
                    let variants: Vec<(String, Vec<Type>)> = e
                        .variants
                        .iter()
                        .map(|v| (v.name.clone(), v.payload.clone()))
                        .collect();
                    for (vname, payload) in variants {
                        if payload.is_empty() {
                            continue;
                        }
                        let tester = format!("((_ is {}) {expr})", smt_variant_ctor(name, &vname));
                        for (idx, pty) in payload.iter().enumerate() {
                            if matches!(pty, Type::Int) {
                                let acc =
                                    format!("({} {expr})", smt_variant_accessor(name, &vname, idx));
                                self.assumptions.push(format!(
                                    "(=> {tester} (and (>= {acc} {I64_MIN_SMT}) (<= {acc} {I64_MAX_SMT})))"
                                ));
                            }
                        }
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn encode_function(&mut self, f: &FnDecl) -> Result<(), String> {
        self.call_stack.insert(f.name.clone());

        // Declare symbolic constants for parameters and add i64 bounds.
        for p in &f.params {
            let sort = self.smt_sort(&p.ty)?;
            let sym = smt_param_name(&p.name);
            self.decls.push(format!("(declare-const {sym} {sort})"));
            self.env.insert(p.name.clone(), sym.clone());
            self.emit_i64_bounds(&sym, &p.ty)?;
        }

        // Encode `requires` preconditions as assumptions.
        for req in &f.requires {
            let cond = self.encode_expr(req, "true", false)?;
            self.assumptions.push(cond);
        }

        // Symbolically execute the function body.
        self.encode_stmts(&f.body, "true")?;

        // Bind `__basan_result` to the symbolic return expression if non-unit.
        if !matches!(f.ret, Type::Unit) {
            let ret_val = self.return_expr.clone().ok_or_else(|| {
                "function does not return a value on all paths".to_string()
            })?;
            let sort = self.smt_sort(&f.ret)?;
            self.decls
                .push(format!("(declare-const __basan_result {sort})"));
            self.assumptions
                .push(format!("(= __basan_result {ret_val})"));
        }

        // Encode `ensures` postconditions as proof obligations.
        if !f.ensures.is_empty() {
            let saved_result = self.env.get("result").cloned();
            if !matches!(f.ret, Type::Unit) {
                self.env
                    .insert("result".to_string(), "__basan_result".to_string());
            }
            for ens in &f.ensures {
                let cond = self.encode_expr(ens, "true", false)?;
                let pretty = render_expr_text(ens);
                self.obligations.push(Obligation {
                    kind: "postcondition".to_string(),
                    label: format!("postcondition `{pretty}`"),
                    span: ens.span,
                    cond_smt: cond,
                });
            }
            if let Some(prev) = saved_result {
                self.env.insert("result".to_string(), prev);
            } else {
                self.env.remove("result");
            }
        }

        self.call_stack.remove(&f.name);
        Ok(())
    }

    fn active_pc(&self, pc: &str) -> String {
        if self.returned_cond == "false" {
            pc.to_string()
        } else if pc == "true" {
            format!("(not {})", self.returned_cond)
        } else {
            format!("(and {pc} (not {}))", self.returned_cond)
        }
    }

    fn encode_stmts(&mut self, stmts: &[Stmt], pc: &str) -> Result<(), String> {
        for stmt in stmts {
            let eff_pc = self.active_pc(pc);
            match &stmt.kind {
                StmtKind::Let { name, init, .. } => {
                    let val = self.encode_expr(init, &eff_pc, true)?;
                    let ty = self.checked.expr_type(init);
                    let sort = self.smt_sort(&ty)?;
                    let tmp = self.fresh("let");
                    self.decls.push(format!("(declare-const {tmp} {sort})"));
                    if let Some(prev) = self.env.get(name).cloned() {
                        self.assumptions
                            .push(format!("(= {tmp} (ite {eff_pc} {val} {prev}))"));
                    } else {
                        self.assumptions.push(format!("(= {tmp} {val})"));
                    }
                    self.env.insert(name.clone(), tmp);
                }
                StmtKind::Set { target, value } => {
                    let rhs = self.encode_expr(value, &eff_pc, true)?;
                    match &target.kind {
                        ExprKind::Var(name) => {
                            let ty = self.checked.expr_type(value);
                            let sort = self.smt_sort(&ty)?;
                            let tmp = self.fresh("set");
                            self.decls.push(format!("(declare-const {tmp} {sort})"));
                            let prev = self
                                .env
                                .get(name)
                                .cloned()
                                .ok_or_else(|| format!("unknown variable `{name}`"))?;
                            self.assumptions
                                .push(format!("(= {tmp} (ite {eff_pc} {rhs} {prev}))"));
                            self.env.insert(name.clone(), tmp);
                        }
                        ExprKind::Field(obj, field_name) => {
                            let ExprKind::Var(var_name) = &obj.kind else {
                                return Err(
                                    "nested field assignment is not supported by Tier-1 Z3 yet"
                                        .to_string(),
                                );
                            };
                            let obj_ty = self.checked.expr_type(obj);
                            let Type::Named(ref sname) = obj_ty else {
                                return Err("field assignment on non-struct".to_string());
                            };
                            let sdecl = self
                                .structs
                                .get(sname)
                                .copied()
                                .ok_or_else(|| format!("unknown struct `{sname}`"))?;
                            let prev = self
                                .env
                                .get(var_name)
                                .cloned()
                                .ok_or_else(|| format!("unknown variable `{var_name}`"))?;
                            let mut ctor_args = Vec::new();
                            for f in &sdecl.fields {
                                if f.name == *field_name {
                                    ctor_args.push(rhs.clone());
                                } else {
                                    ctor_args.push(format!(
                                        "({} {prev})",
                                        smt_field_accessor(sname, &f.name)
                                    ));
                                }
                            }
                            let updated = if ctor_args.is_empty() {
                                smt_struct_ctor(sname)
                            } else {
                                format!("({} {})", smt_struct_ctor(sname), ctor_args.join(" "))
                            };
                            let sort = self.smt_sort(&obj_ty)?;
                            let tmp = self.fresh("setfield");
                            self.decls.push(format!("(declare-const {tmp} {sort})"));
                            self.assumptions
                                .push(format!("(= {tmp} (ite {eff_pc} {updated} {prev}))"));
                            self.env.insert(var_name.clone(), tmp);
                        }
                        _ => {
                            return Err(
                                "index assignment is not supported by Tier-1 Z3 yet".to_string()
                            );
                        }
                    }
                }
                StmtKind::If {
                    cond,
                    then_body,
                    else_body,
                } => {
                    let c = self.encode_expr(cond, &eff_pc, true)?;
                    let cond_sym = self.fresh("cond");
                    self.decls.push(format!("(declare-const {cond_sym} Bool)"));
                    self.assumptions.push(format!("(= {cond_sym} {c})"));

                    let then_pc = if eff_pc == "true" {
                        cond_sym.clone()
                    } else {
                        format!("(and {eff_pc} {cond_sym})")
                    };
                    let else_pc = if eff_pc == "true" {
                        format!("(not {cond_sym})")
                    } else {
                        format!("(and {eff_pc} (not {cond_sym}))")
                    };

                    let env_before = self.env.clone();
                    let ret_before = self.return_expr.clone();
                    let ret_cond_before = self.returned_cond.clone();

                    // Then branch
                    self.encode_stmts(then_body, &then_pc)?;
                    let env_then = self.env.clone();
                    let ret_then = self.return_expr.clone();
                    let ret_cond_then = self.returned_cond.clone();

                    // Else branch
                    self.env = env_before.clone();
                    self.return_expr = ret_before.clone();
                    self.returned_cond = ret_cond_before.clone();
                    match else_body {
                        Some(ElseBranch::Else(stmts)) => self.encode_stmts(stmts, &else_pc)?,
                        Some(ElseBranch::ElseIf(inner)) => {
                            self.encode_stmts(std::slice::from_ref(inner), &else_pc)?;
                        }
                        None => {}
                    }
                    let env_else = self.env.clone();
                    let ret_else = self.return_expr.clone();
                    let ret_cond_else = self.returned_cond.clone();

                    // Merge variable environments
                    let mut merged_env = env_before.clone();
                    for (k, v_then) in &env_then {
                        if let Some(v_else) = env_else.get(k) {
                            if v_then == v_else {
                                merged_env.insert(k.clone(), v_then.clone());
                            } else {
                                merged_env.insert(
                                    k.clone(),
                                    format!("(ite {cond_sym} {v_then} {v_else})"),
                                );
                            }
                        } else {
                            merged_env.insert(k.clone(), v_then.clone());
                        }
                    }
                    for (k, v_else) in &env_else {
                        if !merged_env.contains_key(k) {
                            merged_env.insert(k.clone(), v_else.clone());
                        }
                    }
                    self.env = merged_env;

                    // Merge return values and returned_cond
                    self.return_expr = match (ret_then, ret_else) {
                        (Some(t), Some(e)) => {
                            if t == e {
                                Some(t)
                            } else {
                                Some(format!("(ite {cond_sym} {t} {e})"))
                            }
                        }
                        (Some(t), None) => Some(t),
                        (None, Some(e)) => Some(e),
                        (None, None) => None,
                    };
                    self.returned_cond = if ret_cond_then == ret_cond_else {
                        ret_cond_then
                    } else {
                        format!("(ite {cond_sym} {ret_cond_then} {ret_cond_else})")
                    };
                }
                StmtKind::Match { scrutinee, arms } => {
                    let scrut_val = self.encode_expr(scrutinee, &eff_pc, true)?;
                    let scrut_ty = self.checked.expr_type(scrutinee).clone();
                    let Type::Named(enum_name) = &scrut_ty else {
                        return Err("match on non-enum is not supported by Tier-1 Z3".to_string());
                    };
                    let scrut_sort = self.smt_sort(&scrut_ty)?;
                    let scrut_sym = self.fresh("scrut");
                    self.decls
                        .push(format!("(declare-const {scrut_sym} {scrut_sort})"));
                    self.assumptions
                        .push(format!("(= {scrut_sym} {scrut_val})"));

                    let env_before = self.env.clone();
                    let ret_before = self.return_expr.clone();
                    let ret_cond_before = self.returned_cond.clone();

                    let mut arm_results: Vec<(String, HashMap<String, String>, Option<String>, String)> =
                        Vec::new();
                    let mut prior_arm_conds: Vec<String> = Vec::new();

                    for arm in arms {
                        self.env = env_before.clone();
                        self.return_expr = ret_before.clone();
                        self.returned_cond = ret_cond_before.clone();

                        let arm_match = match &arm.pattern {
                            Pattern::Wildcard => "true".to_string(),
                            Pattern::Variant { variant, binds, .. } => {
                                let ctor = smt_variant_ctor(enum_name, variant);
                                for (idx, bind) in binds.iter().enumerate() {
                                    if bind != "_" {
                                        let acc = smt_variant_accessor(enum_name, variant, idx);
                                        self.env
                                            .insert(bind.clone(), format!("({acc} {scrut_sym})"));
                                    }
                                }
                                format!("((_ is {ctor}) {scrut_sym})")
                            }
                        };

                        let mut cond_parts = vec![arm_match.clone()];
                        for prev in &prior_arm_conds {
                            cond_parts.push(format!("(not {prev})"));
                        }
                        let arm_guard = if cond_parts.len() == 1 {
                            cond_parts[0].clone()
                        } else {
                            format!("(and {})", cond_parts.join(" "))
                        };
                        let arm_pc = if eff_pc == "true" {
                            arm_guard.clone()
                        } else {
                            format!("(and {eff_pc} {arm_guard})")
                        };
                        prior_arm_conds.push(arm_match);

                        self.encode_stmts(&arm.body, &arm_pc)?;
                        arm_results.push((
                            arm_guard,
                            self.env.clone(),
                            self.return_expr.clone(),
                            self.returned_cond.clone(),
                        ));
                    }

                    // Fold arms right-to-left into nested `ite`s.
                    if let Some((_, last_env, last_ret, last_rc)) = arm_results.pop() {
                        let mut merged_env = last_env;
                        let mut merged_ret = last_ret;
                        let mut merged_rc = last_rc;
                        while let Some((guard, a_env, a_ret, a_rc)) = arm_results.pop() {
                            for (k, v_arm) in a_env {
                                if let Some(v_rest) = merged_env.get(&k) {
                                    if v_arm != *v_rest {
                                        merged_env.insert(
                                            k,
                                            format!("(ite {guard} {v_arm} {v_rest})"),
                                        );
                                    }
                                } else {
                                    merged_env.insert(k, v_arm);
                                }
                            }
                            merged_ret = match (a_ret, merged_ret) {
                                (Some(a), Some(r)) => Some(format!("(ite {guard} {a} {r})")),
                                (Some(a), None) => Some(a),
                                (None, Some(r)) => Some(r),
                                (None, None) => None,
                            };
                            merged_rc = format!("(ite {guard} {a_rc} {merged_rc})");
                        }
                        self.env = merged_env;
                        self.return_expr = merged_ret;
                        self.returned_cond = merged_rc;
                    }
                }
                StmtKind::Return(Some(expr)) => {
                    let val = self.encode_expr(expr, &eff_pc, true)?;
                    self.return_expr = match self.return_expr.take() {
                        None => Some(val),
                        Some(prev) => Some(format!("(ite {eff_pc} {val} {prev})")),
                    };
                    self.returned_cond = if self.returned_cond == "false" {
                        eff_pc
                    } else {
                        format!("(or {} {eff_pc})", self.returned_cond)
                    };
                }
                StmtKind::Return(None) => {
                    self.returned_cond = if self.returned_cond == "false" {
                        eff_pc
                    } else {
                        format!("(or {} {eff_pc})", self.returned_cond)
                    };
                }
                StmtKind::ExprStmt(expr) => {
                    let _ = self.encode_expr(expr, &eff_pc, true)?;
                }
                StmtKind::While { .. } | StmtKind::For { .. } | StmtKind::ForEach { .. } => {
                    return Err(
                        "loops are not supported by Tier-1 Z3 yet (will use Tier-2 fuzzer)"
                            .to_string(),
                    );
                }
                StmtKind::Break | StmtKind::Continue => {
                    return Err("loop control flow is not supported by Tier-1 Z3".to_string());
                }
                StmtKind::Print(_) => {
                    return Err(
                        "I/O (`print`) is not supported by Tier-1 Z3 (functions must be pure)"
                            .to_string(),
                    );
                }
            }
        }
        Ok(())
    }

    fn add_obligation(&mut self, kind: &str, label: String, span: Span, pc: &str, prop: String) {
        let cond_smt = if pc == "true" {
            prop
        } else {
            format!("(=> {pc} {prop})")
        };
        self.obligations.push(Obligation {
            kind: kind.to_string(),
            label,
            span,
            cond_smt,
        });
    }

    fn encode_expr(
        &mut self,
        expr: &Expr,
        pc: &str,
        check_panics: bool,
    ) -> Result<String, String> {
        match &expr.kind {
            ExprKind::Int(n) => {
                if *n < 0 {
                    // Handle i64::MIN safely without negating overflow in Rust.
                    let abs = (*n as i128).abs();
                    Ok(format!("(- {abs})"))
                } else {
                    Ok(n.to_string())
                }
            }
            ExprKind::Bool(b) => Ok(if *b { "true" } else { "false" }.to_string()),
            ExprKind::Var(name) => self
                .env
                .get(name)
                .cloned()
                .ok_or_else(|| format!("unbound variable `{name}` in SMT encoder")),
            ExprKind::Unary(op, inner) => {
                let v = self.encode_expr(inner, pc, check_panics)?;
                match op {
                    UnOp::Not => Ok(format!("(not {v})")),
                    UnOp::Neg => {
                        let res = format!("(- {v})");
                        if check_panics {
                            self.add_obligation(
                                "overflow",
                                format!("integer overflow in `{}`", render_expr_text(expr)),
                                expr.span,
                                pc,
                                format!("(and (>= {res} {I64_MIN_SMT}) (<= {res} {I64_MAX_SMT}))"),
                            );
                        }
                        Ok(res)
                    }
                }
            }
            ExprKind::Binary(op, lhs, rhs) => {
                let l = self.encode_expr(lhs, pc, check_panics)?;
                // Short-circuit path conditions for `&&` and `||`.
                let rhs_pc = match op {
                    BinOp::And => {
                        if pc == "true" {
                            l.clone()
                        } else {
                            format!("(and {pc} {l})")
                        }
                    }
                    BinOp::Or => {
                        if pc == "true" {
                            format!("(not {l})")
                        } else {
                            format!("(and {pc} (not {l}))")
                        }
                    }
                    _ => pc.to_string(),
                };
                let r = self.encode_expr(rhs, &rhs_pc, check_panics)?;

                match op {
                    BinOp::Add => {
                        let res = format!("(+ {l} {r})");
                        if check_panics {
                            self.add_obligation(
                                "overflow",
                                format!("integer overflow in `{}`", render_expr_text(expr)),
                                expr.span,
                                pc,
                                format!("(and (>= {res} {I64_MIN_SMT}) (<= {res} {I64_MAX_SMT}))"),
                            );
                        }
                        Ok(res)
                    }
                    BinOp::Sub => {
                        let res = format!("(- {l} {r})");
                        if check_panics {
                            self.add_obligation(
                                "overflow",
                                format!("integer overflow in `{}`", render_expr_text(expr)),
                                expr.span,
                                pc,
                                format!("(and (>= {res} {I64_MIN_SMT}) (<= {res} {I64_MAX_SMT}))"),
                            );
                        }
                        Ok(res)
                    }
                    BinOp::Mul => {
                        let res = format!("(* {l} {r})");
                        if check_panics {
                            self.add_obligation(
                                "overflow",
                                format!("integer overflow in `{}`", render_expr_text(expr)),
                                expr.span,
                                pc,
                                format!("(and (>= {res} {I64_MIN_SMT}) (<= {res} {I64_MAX_SMT}))"),
                            );
                        }
                        Ok(res)
                    }
                    BinOp::Div => {
                        if check_panics {
                            self.add_obligation(
                                "division_by_zero",
                                format!("division by zero in `{}`", render_expr_text(expr)),
                                expr.span,
                                pc,
                                format!("(not (= {r} 0))"),
                            );
                            self.add_obligation(
                                "overflow",
                                format!("integer overflow in `{}`", render_expr_text(expr)),
                                expr.span,
                                pc,
                                format!("(not (and (= {l} {I64_MIN_SMT}) (= {r} (- 1))))"),
                            );
                        }
                        Ok(format!("(basan_div {l} {r})"))
                    }
                    BinOp::Rem => {
                        if check_panics {
                            self.add_obligation(
                                "division_by_zero",
                                format!("modulo by zero in `{}`", render_expr_text(expr)),
                                expr.span,
                                pc,
                                format!("(not (= {r} 0))"),
                            );
                            self.add_obligation(
                                "overflow",
                                format!("integer overflow in `{}`", render_expr_text(expr)),
                                expr.span,
                                pc,
                                format!("(not (and (= {l} {I64_MIN_SMT}) (= {r} (- 1))))"),
                            );
                        }
                        Ok(format!("(basan_rem {l} {r})"))
                    }
                    BinOp::Eq => Ok(format!("(= {l} {r})")),
                    BinOp::Ne => Ok(format!("(not (= {l} {r}))")),
                    BinOp::Lt => Ok(format!("(< {l} {r})")),
                    BinOp::Le => Ok(format!("(<= {l} {r})")),
                    BinOp::Gt => Ok(format!("(> {l} {r})")),
                    BinOp::Ge => Ok(format!("(>= {l} {r})")),
                    BinOp::And => Ok(format!("(and {l} {r})")),
                    BinOp::Or => Ok(format!("(or {l} {r})")),
                }
            }
            ExprKind::StructLit { name, fields, .. } => {
                let sdecl = self
                    .structs
                    .get(name)
                    .copied()
                    .ok_or_else(|| format!("generic or unknown struct `{name}` in Tier-1 Z3"))?;
                let mut field_vals = HashMap::new();
                for (fname, fexpr) in fields {
                    let v = self.encode_expr(fexpr, pc, check_panics)?;
                    field_vals.insert(fname.as_str(), v);
                }
                let mut ordered = Vec::new();
                for f in &sdecl.fields {
                    let v = field_vals
                        .get(f.name.as_str())
                        .ok_or_else(|| format!("missing field `{}`", f.name))?;
                    ordered.push(v.clone());
                }
                if ordered.is_empty() {
                    Ok(smt_struct_ctor(name))
                } else {
                    Ok(format!("({} {})", smt_struct_ctor(name), ordered.join(" ")))
                }
            }
            ExprKind::Field(obj, field_name) => {
                let obj_val = self.encode_expr(obj, pc, check_panics)?;
                let obj_ty = self.checked.expr_type(obj);
                let Type::Named(ref sname) = obj_ty else {
                    return Err(format!(
                        "field access on `{obj_ty}` is not supported by Tier-1 Z3"
                    ));
                };
                Ok(format!(
                    "({} {obj_val})",
                    smt_field_accessor(sname, field_name)
                ))
            }
            ExprKind::EnumLit {
                enum_name,
                variant,
                args,
                ..
            } => {
                let mut enc_args = Vec::new();
                for a in args {
                    enc_args.push(self.encode_expr(a, pc, check_panics)?);
                }
                let ctor = smt_variant_ctor(enum_name, variant);
                if enc_args.is_empty() {
                    Ok(ctor)
                } else {
                    Ok(format!("({ctor} {})", enc_args.join(" ")))
                }
            }
            ExprKind::Call(name, args) => {
                let canonical = lang::canonical_builtin(name).unwrap_or(name.as_str());
                match canonical {
                    "abs" if args.len() == 1 => {
                        let a = self.encode_expr(&args[0], pc, check_panics)?;
                        if check_panics {
                            self.add_obligation(
                                "overflow",
                                format!("integer overflow in `{}`", render_expr_text(expr)),
                                expr.span,
                                pc,
                                format!("(not (= {a} {I64_MIN_SMT}))"),
                            );
                        }
                        Ok(format!("(ite (< {a} 0) (- {a}) {a})"))
                    }
                    "min" if args.len() == 2 => {
                        let a = self.encode_expr(&args[0], pc, check_panics)?;
                        let b = self.encode_expr(&args[1], pc, check_panics)?;
                        Ok(format!("(ite (<= {a} {b}) {a} {b})"))
                    }
                    "max" if args.len() == 2 => {
                        let a = self.encode_expr(&args[0], pc, check_panics)?;
                        let b = self.encode_expr(&args[1], pc, check_panics)?;
                        Ok(format!("(ite (>= {a} {b}) {a} {b})"))
                    }
                    "assert" if args.len() == 1 => {
                        let c = self.encode_expr(&args[0], pc, check_panics)?;
                        if check_panics {
                            self.add_obligation(
                                "assertion",
                                format!("assertion `{}`", render_expr_text(&args[0])),
                                expr.span,
                                pc,
                                c,
                            );
                        }
                        Ok("true".to_string())
                    }
                    "assert_eq" if args.len() == 2 => {
                        let a = self.encode_expr(&args[0], pc, check_panics)?;
                        let b = self.encode_expr(&args[1], pc, check_panics)?;
                        if check_panics {
                            self.add_obligation(
                                "assertion",
                                format!(
                                    "assertion `{} == {}`",
                                    render_expr_text(&args[0]),
                                    render_expr_text(&args[1])
                                ),
                                expr.span,
                                pc,
                                format!("(= {a} {b})"),
                            );
                        }
                        Ok("true".to_string())
                    }
                    _ => {
                        // Inline pure non-recursive user helper function if available.
                        if let Some(callee) = self.fns.get(name).copied() {
                            if self.call_stack.contains(&callee.name) {
                                return Err(format!(
                                    "recursive call to `{}` is not supported by Tier-1 Z3 yet",
                                    callee.name
                                ));
                            }
                            if !callee.type_params.is_empty() {
                                return Err(format!(
                                    "generic call to `{}` is not supported by Tier-1 Z3 yet",
                                    callee.name
                                ));
                            }
                            let mut arg_vals = Vec::new();
                            for a in args {
                                arg_vals.push(self.encode_expr(a, pc, check_panics)?);
                            }

                            let saved_env = self.env.clone();
                            let saved_ret = self.return_expr.clone();
                            let saved_rc = self.returned_cond.clone();

                            self.env.clear();
                            for (p, v) in callee.params.iter().zip(arg_vals.into_iter()) {
                                self.env.insert(p.name.clone(), v);
                            }
                            self.return_expr = None;
                            self.returned_cond = "false".to_string();
                            self.call_stack.insert(callee.name.clone());

                            // Check callee preconditions at the call site.
                            if check_panics {
                                for req in &callee.requires {
                                    let rc = self.encode_expr(req, pc, false)?;
                                    self.add_obligation(
                                        "precondition",
                                        format!(
                                            "precondition `{}` of `{}`",
                                            render_expr_text(req),
                                            callee.name
                                        ),
                                        expr.span,
                                        pc,
                                        rc,
                                    );
                                }
                            }

                            let body_res = self.encode_stmts(&callee.body, pc);
                            let callee_ret = self.return_expr.clone();

                            self.call_stack.remove(&callee.name);
                            self.env = saved_env;
                            self.return_expr = saved_ret;
                            self.returned_cond = saved_rc;

                            body_res?;
                            callee_ret.ok_or_else(|| {
                                format!("helper `{}` did not return a value", callee.name)
                            })
                        } else {
                            Err(format!(
                                "call to `{name}` is not supported by Tier-1 Z3 yet"
                            ))
                        }
                    }
                }
            }
            _ => Err(format!(
                "expression `{}` is not supported by Tier-1 Z3 yet (will use Tier-2 fuzzer)",
                render_expr_text(expr)
            )),
        }
    }

    fn emit_datatypes(&self, out: &mut String) {
        // Emit all SMT-compatible non-generic structs and enums.
        let mut datatypes = Vec::new();
        for s in &self.checked.module.structs {
            if !s.type_params.is_empty() {
                continue;
            }
            if s.fields.iter().all(|f| self.smt_sort(&f.ty).is_ok()) {
                let mut fields_smt = String::new();
                for f in &s.fields {
                    let sort = self.smt_sort(&f.ty).unwrap();
                    fields_smt.push_str(&format!(
                        " ({} {sort})",
                        smt_field_accessor(&s.name, &f.name)
                    ));
                }
                datatypes.push((
                    format!("({} 0)", smt_type_name(&s.name)),
                    format!("(({}{fields_smt}))", smt_struct_ctor(&s.name)),
                ));
            }
        }
        for e in &self.checked.module.enums {
            if !e.type_params.is_empty() {
                continue;
            }
            let ok = e
                .variants
                .iter()
                .all(|v| v.payload.iter().all(|t| self.smt_sort(t).is_ok()));
            if ok && !e.variants.is_empty() {
                let mut variants_smt = String::new();
                for v in &e.variants {
                    variants_smt.push_str(&format!(" ({}", smt_variant_ctor(&e.name, &v.name)));
                    for (idx, p) in v.payload.iter().enumerate() {
                        let sort = self.smt_sort(p).unwrap();
                        variants_smt.push_str(&format!(
                            " ({} {sort})",
                            smt_variant_accessor(&e.name, &v.name, idx)
                        ));
                    }
                    variants_smt.push(')');
                }
                datatypes.push((
                    format!("({} 0)", smt_type_name(&e.name)),
                    format!("({variants_smt})"),
                ));
            }
        }
        if !datatypes.is_empty() {
            out.push_str("(declare-datatypes (");
            for (i, (decl, _)) in datatypes.iter().enumerate() {
                if i > 0 {
                    out.push(' ');
                }
                out.push_str(decl);
            }
            out.push_str(") (");
            for (i, (_, body)) in datatypes.iter().enumerate() {
                if i > 0 {
                    out.push(' ');
                }
                out.push_str(body);
            }
            out.push_str("))\n");
        }
    }

    fn build_smt_script(&self, f: &FnDecl) -> String {
        let mut out = String::new();
        out.push_str("(set-logic ALL)\n");
        out.push_str("(set-option :produce-models true)\n");
        out.push_str("(set-option :timeout 5000)\n");

        // Exact Rust truncating i64 division and remainder over mathematical Int.
        out.push_str(
            "(define-fun basan_div ((a Int) (b Int)) Int\n  (ite (>= a 0)\n    (ite (>= b 0) (div a b) (- (div a (- b))))\n    (ite (>= b 0) (- (div (- a) b)) (div (- a) (- b)))))\n",
        );
        out.push_str("(define-fun basan_rem ((a Int) (b Int)) Int (- a (* (basan_div a b) b)))\n");

        self.emit_datatypes(&mut out);

        for decl in &self.decls {
            out.push_str(decl);
            out.push('\n');
        }
        for assumption in &self.assumptions {
            out.push_str(&format!("(assert {assumption})\n"));
        }

        // Check each obligation independently with push/pop.
        let mut query_vars: Vec<String> = f
            .params
            .iter()
            .map(|p| smt_param_name(&p.name))
            .collect();
        if !matches!(f.ret, Type::Unit) {
            query_vars.push("__basan_result".to_string());
        }

        for (idx, ob) in self.obligations.iter().enumerate() {
            out.push_str(&format!("(echo \"__OB_{idx}\")\n"));
            out.push_str("(push 1)\n");
            out.push_str(&format!("(assert (not {}))\n", ob.cond_smt));
            out.push_str("(check-sat)\n");
            if !query_vars.is_empty() {
                out.push_str(&format!("(get-value ({}))\n", query_vars.join(" ")));
            }
            out.push_str("(pop 1)\n");
        }
        out
    }
}

fn interpret_z3_output(f: &FnDecl, encoder: &Encoder<'_>, stdout: &str) -> FnVerifyReport {
    let lines: Vec<&str> = stdout.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let mut i = 0usize;
    let mut checked_count = 0usize;

    while i < lines.len() {
        let line = lines[i];
        let Some(idx_str) = line
            .strip_prefix("\"__OB_")
            .and_then(|s| s.strip_suffix('"'))
            .or_else(|| line.strip_prefix("__OB_"))
        else {
            i += 1;
            continue;
        };
        let Ok(ob_idx) = idx_str.parse::<usize>() else {
            i += 1;
            continue;
        };
        let Some(ob) = encoder.obligations.get(ob_idx) else {
            i += 1;
            continue;
        };
        i += 1;
        if i >= lines.len() {
            break;
        }
        let status = lines[i];
        i += 1;
        match status {
            "unsat" => {
                checked_count += 1;
                // Z3 prints an error for `(get-value ...)` after unsat; skip until next __OB_.
                while i < lines.len() && !is_ob_marker(lines[i]) {
                    i += 1;
                }
            }
            "sat" => {
                let mut model_buf = String::new();
                while i < lines.len() && !is_ob_marker(lines[i]) {
                    model_buf.push_str(lines[i]);
                    model_buf.push(' ');
                    i += 1;
                }
                let values = parse_get_value(&model_buf);
                let mut inputs = Vec::new();
                for p in &f.params {
                    let sym = smt_param_name(&p.name);
                    let val = values
                        .get(&sym)
                        .map(|v| format_smt_value(v))
                        .unwrap_or_else(|| "?".to_string());
                    inputs.push((p.name.clone(), val));
                }
                let actual_return =
                    if ob.kind == "postcondition" && !matches!(f.ret, Type::Unit) {
                        values.get("__basan_result").map(|v| format_smt_value(v))
                    } else {
                        None
                    };
                return FnVerifyReport {
                    name: f.name.clone(),
                    status: VerifyStatus::Falsified,
                    tier: Some("z3".to_string()),
                    obligations_checked: checked_count + 1,
                    cases_checked: None,
                    counterexample: Some(Counterexample {
                        kind: ob.kind.clone(),
                        obligation: ob.label.clone(),
                        line: ob.span.line,
                        col: ob.span.col,
                        inputs,
                        actual_return,
                    }),
                    reason: None,
                };
            }
            "unknown" => {
                return FnVerifyReport {
                    name: f.name.clone(),
                    status: VerifyStatus::Unsupported,
                    tier: Some("z3".to_string()),
                    obligations_checked: checked_count,
                    cases_checked: None,
                    counterexample: None,
                    reason: Some(format!("Z3 returned `unknown` for {}", ob.label)),
                };
            }
            other => {
                return FnVerifyReport {
                    name: f.name.clone(),
                    status: VerifyStatus::Error,
                    tier: Some("z3".to_string()),
                    obligations_checked: checked_count,
                    cases_checked: None,
                    counterexample: None,
                    reason: Some(format!("unexpected Z3 response: {other}")),
                };
            }
        }
    }

    if checked_count == encoder.obligations.len() {
        FnVerifyReport {
            name: f.name.clone(),
            status: VerifyStatus::Proved,
            tier: Some("z3".to_string()),
            obligations_checked: checked_count,
            cases_checked: None,
            counterexample: None,
            reason: None,
        }
    } else {
        FnVerifyReport {
            name: f.name.clone(),
            status: VerifyStatus::Error,
            tier: Some("z3".to_string()),
            obligations_checked: checked_count,
            cases_checked: None,
            counterexample: None,
            reason: Some(format!(
                "Z3 checked {checked_count}/{} obligations (raw output: {})",
                encoder.obligations.len(),
                stdout.lines().take(4).collect::<Vec<_>>().join(" | ")
            )),
        }
    }
}

fn is_ob_marker(line: &str) -> bool {
    line.starts_with("__OB_") || line.starts_with("\"__OB_")
}

/// Find the `z3` binary on `BASAN_Z3`, `XUAN_Z3`, `PATH`, or common Windows install paths.
pub fn find_z3() -> Option<PathBuf> {
    for var in ["BASAN_Z3", "XUAN_Z3"] {
        if let Ok(path) = env::var(var) {
            let p = PathBuf::from(path);
            if p.exists() {
                return Some(p);
            }
        }
    }
    if Command::new("z3")
        .arg("--version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
    {
        return Some(PathBuf::from("z3"));
    }
    #[cfg(windows)]
    {
        if let Ok(local) = env::var("LOCALAPPDATA") {
            let link = PathBuf::from(&local)
                .join("Microsoft")
                .join("WinGet")
                .join("Links")
                .join("z3.exe");
            if link.exists() {
                return Some(link);
            }
            let pkgs = PathBuf::from(&local)
                .join("Microsoft")
                .join("WinGet")
                .join("Packages");
            if let Ok(entries) = std::fs::read_dir(&pkgs) {
                for entry in entries.flatten() {
                    let name = entry.file_name();
                    if name.to_string_lossy().starts_with("Microsoft.Z3") {
                        if let Ok(sub) = std::fs::read_dir(entry.path()) {
                            for child in sub.flatten() {
                                let bin = child.path().join("bin").join("z3.exe");
                                if bin.exists() {
                                    return Some(bin);
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    None
}

fn run_z3(script: &str) -> Result<String, String> {
    let z3 = find_z3().ok_or_else(|| {
        "cannot find `z3` on PATH (install Z3 or set BASAN_Z3=/path/to/z3)".to_string()
    })?;
    let mut child = Command::new(&z3)
        .arg("-in")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("failed to launch `{}`: {e}", z3.display()))?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(script.as_bytes())
            .map_err(|e| format!("failed to write SMT script to z3: {e}"))?;
    }
    let output = child
        .wait_with_output()
        .map_err(|e| format!("failed waiting for z3: {e}"))?;
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// Parse Z3's `((var1 val1) (var2 val2) ...)` response from `(get-value ...)`.
fn parse_get_value(s: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let trimmed = s.trim();
    let Some(inner) = trimmed.strip_prefix('(').and_then(|t| t.strip_suffix(')')) else {
        return map;
    };
    let bytes = inner.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() || bytes[i] != b'(' {
            break;
        }
        // Find matching ')' for this `(name value)` pair.
        let start = i + 1;
        let mut depth = 1usize;
        i += 1;
        while i < bytes.len() && depth > 0 {
            if bytes[i] == b'(' {
                depth += 1;
            } else if bytes[i] == b')' {
                depth -= 1;
            }
            i += 1;
        }
        let pair = inner[start..i - 1].trim();
        if let Some(ws) = pair.find(|c: char| c.is_ascii_whitespace()) {
            let name = pair[..ws].trim().to_string();
            let val = pair[ws..].trim().to_string();
            map.insert(name, val);
        }
    }
    map
}

/// Turn raw SMT-LIB2 model values like `(- 5)` or `(mk_Point 1 (- 2))` into
/// clean human-readable strings like `-5` or `Point(1, -2)`.
fn format_smt_value(raw: &str) -> String {
    let t = raw.trim();
    if let Some(inner) = t.strip_prefix("(- ").and_then(|s| s.strip_suffix(')')) {
        return format!("-{}", inner.trim());
    }
    if let Some(inner) = t.strip_prefix('(').and_then(|s| s.strip_suffix(')')) {
        let parts = split_sexp_top(inner);
        if let Some((head, tail)) = parts.split_first() {
            let clean_head = head
                .strip_prefix("mk_")
                .or_else(|| head.strip_prefix("v_"))
                .unwrap_or(head)
                .replace("__", "::");
            if tail.is_empty() {
                return clean_head;
            }
            let args: Vec<String> = tail.iter().map(|a| format_smt_value(a)).collect();
            return format!("{clean_head}({})", args.join(", "));
        }
    }
    t.strip_prefix("mk_")
        .or_else(|| t.strip_prefix("v_"))
        .unwrap_or(t)
        .replace("__", "::")
}

fn split_sexp_top(s: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        let start = i;
        if bytes[i] == b'(' {
            let mut depth = 1usize;
            i += 1;
            while i < bytes.len() && depth > 0 {
                if bytes[i] == b'(' {
                    depth += 1;
                } else if bytes[i] == b')' {
                    depth -= 1;
                }
                i += 1;
            }
        } else {
            while i < bytes.len() && !bytes[i].is_ascii_whitespace() {
                i += 1;
            }
        }
        parts.push(s[start..i].to_string());
    }
    parts
}

fn render_expr_text(expr: &Expr) -> String {
    render::render_expr_en(expr)
}

fn smt_param_name(name: &str) -> String {
    format!("p_{name}")
}

fn smt_type_name(name: &str) -> String {
    format!("T_{name}")
}

fn smt_struct_ctor(name: &str) -> String {
    format!("mk_{name}")
}

fn smt_field_accessor(struct_name: &str, field: &str) -> String {
    format!("f_{struct_name}_{field}")
}

fn smt_variant_ctor(enum_name: &str, variant: &str) -> String {
    format!("v_{enum_name}__{variant}")
}

fn smt_variant_accessor(enum_name: &str, variant: &str, idx: usize) -> String {
    format!("va_{enum_name}_{variant}_{idx}")
}
