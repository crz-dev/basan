use basan_core::fuzz;
use basan_core::smt::{self, VerifyStatus};

#[test]
fn contract_type_error_rejected() {
    let src = r#"
fn bad(x: int) -> int
  requires x + 1
{
  x
}
"#;
    let err = basan_core::compile_source_for_verify(src).unwrap_err();
    assert!(
        err.iter()
            .any(|d| d.message.contains("`requires` contract must be `bool`")),
        "expected bool contract error, got: {err:?}"
    );
}

#[test]
fn ensures_binds_result_only_in_contract() {
    let src = r#"
fn ok(x: int) -> int
  requires x >= 0 && x < 100
  ensures result == x + 1
{
  x + 1
}
"#;
    let compiled = basan_core::compile_source_for_verify(src).expect("should compile");
    let ir = &compiled.ir;
    assert!(ir.contains("(requires "), "IR should contain requires: {ir}");
    assert!(ir.contains("(ensures "), "IR should contain ensures: {ir}");

    let formatted = basan_core::render::render_module(&compiled.checked, &basan_core::lang::EN);
    assert!(formatted.contains("requires "), "fmt should preserve requires: {formatted}");
    assert!(formatted.contains("ensures "), "fmt should preserve ensures: {formatted}");
}

#[test]
fn z3_proves_valid_contracts_and_catches_bugs() {
    if smt::find_z3().is_none() {
        return;
    }

    let proved_src = r#"
fn clamp(x: int, lo: int, hi: int) -> int
  requires lo <= hi
  ensures result >= lo && result <= hi
{
  if x < lo { return lo }
  if x > hi { return hi }
  x
}

fn safe_div(a: int, b: int) -> int
  requires b != 0
  requires !(a == -9223372036854775807 - 1 && b == -1)
  ensures result * b == a - (a % b)
{
  a / b
}
"#;
    let compiled = basan_core::compile_source_for_verify(proved_src).expect("compile");
    let report = smt::verify_module(&compiled.checked, false);
    assert_eq!(report.functions.len(), 2);
    for f in &report.functions {
        assert_eq!(f.status, VerifyStatus::Proved, "expected proved for {}: {:?}", f.name, f);
    }

    let buggy_src = r#"
fn bad_discount(price: int, pct: int) -> int
  requires price >= 0 && price <= 1000
  requires pct >= 0 && pct <= 105
  ensures result >= 0
{
  price - (price * pct) / 100
}

fn bad_div(a: int, b: int) -> int
  requires a >= 0 && b >= 0
  ensures result >= 0
{
  a / b
}

fn bad_mid(lo: int, hi: int) -> int
  requires lo >= 0 && hi >= lo
  ensures result >= lo && result <= hi
{
  (lo + hi) / 2
}
"#;
    let compiled = basan_core::compile_source_for_verify(buggy_src).expect("compile");
    let report = smt::verify_module(&compiled.checked, false);
    assert_eq!(report.functions.len(), 3);

    assert_eq!(report.functions[0].status, VerifyStatus::Falsified);
    let ce0 = report.functions[0].counterexample.as_ref().unwrap();
    assert_eq!(ce0.kind, "postcondition");
    assert!(ce0.actual_return.is_some());

    assert_eq!(report.functions[1].status, VerifyStatus::Falsified);
    let ce1 = report.functions[1].counterexample.as_ref().unwrap();
    assert_eq!(ce1.kind, "division_by_zero");
    assert!(ce1.actual_return.is_none());

    assert_eq!(report.functions[2].status, VerifyStatus::Falsified);
    let ce2 = report.functions[2].counterexample.as_ref().unwrap();
    assert_eq!(ce2.kind, "overflow");
    assert!(ce2.actual_return.is_none());
}

#[test]
fn z3_handles_structs_and_enums() {
    if smt::find_z3().is_none() {
        return;
    }

    let src = r#"
struct Interval { start: int, end: int }

enum Status { Open(int), Closed }

fn width(iv: Interval) -> int
  requires iv.start >= 0 && iv.start <= iv.end && iv.end <= 1000000
  ensures result >= 0
{
  iv.end - iv.start
}

fn close_or_keep(s: Status) -> int
  ensures result >= 0
{
  match s {
    Status::Open(n) => {
      if n >= 0 { return n }
      return 0
    }
    Status::Closed => { return 0 }
  }
}
"#;
    let compiled = basan_core::compile_source_for_verify(src).expect("compile");
    let report = smt::verify_module(&compiled.checked, false);
    assert_eq!(report.functions.len(), 2);
    for f in &report.functions {
        assert_eq!(f.status, VerifyStatus::Proved, "expected proved for {}: {:?}", f.name, f);
    }
}

#[test]
fn unsupported_loops_report_cleanly() {
    let src = r#"
fn sum_to(n: int) -> int
  requires n >= 0
  ensures result >= 0
{
  let s = 0;
  for i in 0..n {
    s = s + i;
  }
  s
}
"#;
    let compiled = basan_core::compile_source_for_verify(src).expect("compile");
    let report = smt::verify_module(&compiled.checked, false);
    assert_eq!(report.functions.len(), 1);
    assert_eq!(report.functions[0].status, VerifyStatus::Unsupported);
}

#[test]
fn two_tier_checks_loops_and_shrinks_collection_bugs() {
    let src = r#"
fn clamp(x: int, lo: int, hi: int) -> int
  requires lo <= hi
  ensures result >= lo && result <= hi
{
  if x < lo { return lo }
  if x > hi { return hi }
  x
}

fn sum_positive(xs: [int]) -> int
  requires len(xs) <= 20
  ensures result >= 0
{
  let total = 0;
  for x in xs {
    if x > 0 && x <= 1000000 {
      total = total + x;
    }
  }
  total
}

fn buggy_first(xs: [int]) -> int
  ensures result == xs[0]
{
  xs[0]
}

fn buggy_sum_nonneg(xs: [int]) -> int
  requires len(xs) <= 10
  ensures result >= 0
{
  let s = 0;
  for x in xs {
    if x >= -1000 && x <= 1000 {
      s = s + x;
    }
  }
  s
}
"#;
    let compiled = basan_core::compile_source_for_verify(src).expect("compile");
    let report = fuzz::verify_two_tier(&compiled.checked, false, 500);
    assert_eq!(report.functions.len(), 4);

    // Tier-1 Z3 proves clamp (when z3 is installed).
    if smt::find_z3().is_some() {
        assert_eq!(report.functions[0].status, VerifyStatus::Proved);
        assert_eq!(report.functions[0].tier.as_deref(), Some("z3"));
    }

    // Tier-2 fuzzer checks sum_positive across 500 cases.
    assert_eq!(report.functions[1].status, VerifyStatus::Checked);
    assert_eq!(report.functions[1].tier.as_deref(), Some("fuzz"));
    assert_eq!(report.functions[1].cases_checked, Some(500));

    // Tier-2 catches buggy_first and shrinks counterexample to empty list `[]`.
    assert_eq!(report.functions[2].status, VerifyStatus::Falsified);
    let ce2 = report.functions[2].counterexample.as_ref().unwrap();
    assert_eq!(ce2.kind, "index_out_of_bounds");
    assert_eq!(ce2.inputs, vec![("xs".to_string(), "[]".to_string())]);

    // Tier-2 catches buggy_sum_nonneg and shrinks counterexample to `[-1]`.
    assert_eq!(report.functions[3].status, VerifyStatus::Falsified);
    let ce3 = report.functions[3].counterexample.as_ref().unwrap();
    assert_eq!(ce3.kind, "postcondition");
    assert_eq!(ce3.inputs, vec![("xs".to_string(), "[-1]".to_string())]);
    assert_eq!(ce3.actual_return.as_deref(), Some("-1"));
}

#[test]
fn emit_library_produces_compilable_pub_rust() {
    let src = r#"
struct Interval { start: int, end: int }

fn width(iv: Interval) -> int
  requires iv.start >= 0 && iv.start <= iv.end && iv.end <= 1000000
  ensures result >= 0
{
  iv.end - iv.start
}
"#;
    let compiled = basan_core::compile_source_for_verify(src).expect("compile");
    let report = fuzz::verify_two_tier(&compiled.checked, false, 100);
    let rust = basan_core::codegen::emit_library(&compiled.checked, Some(&report), true);

    assert!(rust.contains("pub struct Interval"));
    assert!(rust.contains("pub start: i64"));
    assert!(rust.contains("pub fn width("));
    assert!(rust.contains("/// - `requires "));
    assert!(rust.contains("/// - `ensures "));
    assert!(rust.contains("debug_assert!"));
    if smt::find_z3().is_some() {
        assert!(rust.contains("/// Verified by Basan [z3]:"));
    }

    // Prove the emitted Rust compiles cleanly as a standalone library crate.
    let dir = std::env::temp_dir().join("basan-test-emit-lib");
    let _ = std::fs::create_dir_all(&dir);
    let rs_path = dir.join("interval_lib.rs");
    let rlib_path = dir.join("libinterval_lib.rlib");
    std::fs::write(&rs_path, &rust).expect("write emitted rust");
    let out = std::process::Command::new("rustc")
        .arg("--edition")
        .arg("2021")
        .arg("--crate-type")
        .arg("lib")
        .arg(&rs_path)
        .arg("-o")
        .arg(&rlib_path)
        .output()
        .expect("run rustc");
    assert!(
        out.status.success(),
        "emitted library failed to compile:\n{}\n---\n{rust}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn closure_return_type_mismatch_caught_by_checker() {
    let src = r#"
fn main() {
  let f = fn(x: int) -> int {
    if x > 0 {
      return "oops"
    }
    return x
  };
  print(f(1))
}
"#;
    let err = basan_core::compile(src).unwrap_err();
    assert!(
        err.iter()
            .any(|d| d.message.contains("returning `string` from a closure returning `int`")),
        "expected closure return mismatch, got: {err:?}"
    );
}

#[test]
fn json_decode_returns_err_instead_of_panicking() {
    let src = r#"
struct Item { name: string, count: int }

fn main() {
  let r = json_decode(Item, "{\"name\":\"a\",\"count\":\"not_a_number\"}");
  print(is_err(r))
}
"#;
    let out = basan_core::compile_to_rust(src).expect("compile");
    assert!(out.rust.contains("__basan_try_int"));
    assert!(out.rust.contains("__basan_expect_obj"));

    let dir = std::env::temp_dir().join("basan-test-json-decode-err");
    let _ = std::fs::create_dir_all(&dir);
    let rs_path = dir.join("main.rs");
    let exe_path = dir.join(if cfg!(windows) { "main.exe" } else { "main" });
    std::fs::write(&rs_path, &out.rust).expect("write");
    let status = std::process::Command::new("rustc")
        .arg("--edition")
        .arg("2021")
        .arg(&rs_path)
        .arg("-o")
        .arg(&exe_path)
        .status()
        .expect("rustc");
    assert!(status.success());
    let run = std::process::Command::new(&exe_path).output().expect("run");
    assert!(run.status.success(), "program should not panic on bad json_decode");
    assert_eq!(String::from_utf8_lossy(&run.stdout).trim(), "true");
}
