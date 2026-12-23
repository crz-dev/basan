use basan_core::{compile, compile_to_rust, lang, render};
use std::process::Command;

const FIZZBUZZ: &str = r#"
fn classify(n: int) -> string {
  if n % 15 == 0 { return "FizzBuzz"; }
  if n % 3 == 0 { return "Fizz"; }
  if n % 5 == 0 { return "Buzz"; }
  return to_string(n);
}
fn main() {
  for i in 1..16 {
    print(classify(i));
  }
}
"#;

#[test]
fn compiles_english_source() {
    let out = compile_to_rust("fn main() { print(\"hi\"); }").unwrap();
    assert!(out.rust.contains("fn main()"));
    assert!(out.rust.contains("println!(\"{}\", String::from(\"hi\"))"));
    assert!(out.compiled.ir.contains("(print (string \"hi\"))"));
}

#[test]
fn chinese_and_hybrid_keywords_are_accepted() {
    let zh = "函 加(a: 整, b: 整) -> 整 { 返 a + b; }\n函 main() { 令 r: 整 = 加(2, 3); 印(r); }";
    compile(zh).unwrap();

    let hy = "fn 加(a: 整, b: 整) -> 整 { return a + b; }\nfn main() { let r: 整 = 加(2, 3); print(r); }";
    compile(hy).unwrap();
}

#[test]
fn full_width_punctuation_is_normalized() {
    let src = "fn main（）｛ 印（\"ok\"）； ｝";
    compile(src).unwrap();
}

#[test]
fn bare_return_and_angle_result_alias_run() {
    let src = r#"
fn f() -> Result<int> { return ok(1) }
fn done() { 返 }
fn main() { 返; }
"#;
    let out = compile_to_rust(src).unwrap();
    let run = run_generated("bare-return", &out.rust, &[], None);
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
}

#[test]
fn chinese_identifiers_do_not_split_on_keywords() {
    let src = r#"
构 Item { name: 串 }
函 构建报告(xs: [整]) -> 整 { 长(xs) }
函 main() {
  设 命令 = 1
  设 配置 = 2
  设 当前 = 3
  印 命令 + 配置 + 当前 + 构建报告([1, 2])
}
"#;
    let out = compile_to_rust(src).unwrap();
    let run = run_generated("cjk-identifiers", &out.rust, &[], None);
    assert!(run.status.success());
    assert_eq!(String::from_utf8_lossy(&run.stdout), "8\n");
}

#[test]
fn no_space_chinese_compounds_still_parse() {
    let src = "函 f(n:整)->整{若n%2==0{返n}\n返0}\n函 main(){设xs=[1,2]\n逐x于xs{印x}\n若 1==2{印0}否则若 1==1{印f(2)}否则{印0}}";
    compile(src).unwrap();
    compile("函 main(){设 xs=[1,2] 逐项于xs{印项}}").unwrap();
    compile("函 f() -> 整 { 设 值 = 1 返值}\n函 main(){印 f()}").unwrap();
}

#[test]
fn typed_json_decode_reads_struct_and_list() {
    let src = r#"
构 Item { name: 串, qty: 整, ok: 布 }
函 main() -> 结果[整] {
  设 xs = 解包(解JSON为([Item], `[{"name":"a","qty":1,"ok":true}]`))
  印 长(xs)
  印 xs[0].name
  印 xs[0].qty
  设 one = 解包(解JSON为(Item, `{"name":"b","qty":2,"ok":false}`))
  印 one.name
  好(0)
}
"#;
    let out = compile_to_rust(src).unwrap();
    let run = run_generated("json-decode", &out.rust, &[], None);
    assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
    assert_eq!(String::from_utf8_lossy(&run.stdout), "1\na\n1\nb\n");
}

#[test]
fn interpolation_accepts_expressions() {
    let src = "函 add(a: 整, b: 整) -> 整 { a + b }\n函 main(){ 设 x = 1 设 y = 2 印 \"sum={add(x, y)} and {x + y}\" }";
    let out = compile_to_rust(src).unwrap();
    let run = run_generated("interp-expr", &out.rust, &[], None);
    assert!(run.status.success());
    assert_eq!(String::from_utf8_lossy(&run.stdout), "sum=3 and 3\n");
}

#[test]
fn json_object_in_normal_string_is_literal() {
    let src = r#"fn main() { print("{\"a\":1}") }"#;
    let out = compile_to_rust(src).unwrap();
    let run = run_generated("json-literal", &out.rust, &[], None);
    assert!(run.status.success());
    assert_eq!(String::from_utf8_lossy(&run.stdout), "{\"a\":1}\n");
}

#[test]
fn typed_empty_list_may_omit_call() {
    let src = "函 main(){ 设 xs = [整] 推(xs, 1) 印 长(xs) }";
    let out = compile_to_rust(src).unwrap();
    let run = run_generated("typed-empty", &out.rust, &[], None);
    assert!(run.status.success());
    assert_eq!(String::from_utf8_lossy(&run.stdout), "1\n");
}

#[test]
fn return_type_may_omit_arrow() {
    let src = "函 f() 整 { 1 }\n函 g() [整] { [1] }\n函 h() 结果[整] { 好(1) }\n函 main(){印 f() 印 g()[0] 印 解包(h())}";
    let out = compile_to_rust(src).unwrap();
    let run = run_generated("no-arrow", &out.rust, &[], None);
    assert!(run.status.success());
    assert_eq!(String::from_utf8_lossy(&run.stdout), "1\n1\n1\n");
}

#[test]
fn unit_return_aliases_compile() {
    let src = "函 a() -> 空 { 返 }\n函 b() -> () { 返 }\n函 c() -> unit { 返 }\n函 main() { a() }";
    compile(src).unwrap();
}

#[test]
fn continue_and_break_synonyms_compile() {
    compile("fn main() { 逐 i 于 0..3 { 若 i == 1 { 继 } 若 i == 2 { 停止 } 印 i } }").unwrap();
}

#[test]
fn json_scalar_aliases_compile() {
    let src = "fn main() { let j = 解包(解JSON(`{\"n\":1}`)); 印 JSON取整(JSON路径(j, \"n\")); 印 JSON取串(j, \"n\"); 印 JSON取整(j, \"n\"); }";
    compile(src).unwrap();
}

#[test]
fn raw_strings_keep_braces_and_backslashes() {
    let src = "fn main() { print(`{\"a\":1}`); print(`C:\\tmp`); }";
    let out = compile_to_rust(src).unwrap();
    let run = run_generated("raw-string", &out.rust, &[], None);
    assert!(run.status.success());
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "{\"a\":1}\nC:\\tmp\n"
    );
}

#[test]
fn inclusive_ranges_and_full_width_digits_work() {
    let src = "fn main() { let mut sum: int = 0; for i in １..=５ { sum = sum + i; } print(sum); }";
    let out = compile_to_rust(src).unwrap();
    assert!(out.rust.contains("1..=5"));
}

#[test]
fn string_indexing_reads_one_character() {
    let out = compile_to_rust("fn main() { let s = \"ab\"; print(s[0]); }").unwrap();
    assert!(out.rust.contains("__basan_char_at"), "{}", out.rust);
}

#[test]
fn rust_style_method_calls_lower_to_builtins() {
    let out = compile_to_rust(
        "fn main() { let mut xs = [1, 2]; xs.push(3); print(xs.len()); print(\" ab \".trim()); }",
    )
    .unwrap();
    assert!(out.rust.contains("xs.push(3)"), "{}", out.rust);
    assert!(out.rust.contains(".len() as i64"), "{}", out.rust);
    assert!(out.rust.contains(".trim().to_string()"), "{}", out.rust);
}

const COLLECTIONS: &str = r#"
struct Point {
  x: int,
  y: int,
}

fn total(xs: [int]) -> int {
  let mut sum: int = 0;
  for x in xs {
    sum = sum + x;
  }
  return sum;
}

fn main() {
  let mut xs: [int] = [1, 2, 3];
  push(xs, 4);
  print(len(xs));
  print(total(xs));
  print(xs[2]);

  let p: Point = Point { x: 3, y: 4 };
  print(p.x + p.y);
  let q: Point = Point { y: p.y, x: p.x };
  print(q);

  for c in "abc" {
    print(c);
  }
}
"#;

#[test]
fn collections_structs_and_string_iteration_round_trip() {
    let compiled = compile(COLLECTIONS).unwrap();
    for v in basan_core::lang::variants() {
        let rendered = render::render_module(&compiled.checked, v);
        let reparsed = compile(&rendered).unwrap();
        assert_eq!(
            compiled.ir, reparsed.ir,
            "collections round-trip failed for {}:\n{rendered}",
            v.id
        );
        assert!(rendered.contains("Point"));
    }
}

#[test]
fn collections_structs_and_string_iteration_run() {
    let out = compile_to_rust(COLLECTIONS).unwrap();
    let dir = std::env::temp_dir().join(format!("xuan-collections-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let src = dir.join("main.rs");
    let exe = dir.join(if cfg!(windows) { "prog.exe" } else { "prog" });
    std::fs::write(&src, &out.rust).unwrap();
    let status = Command::new("rustc")
        .arg("--edition")
        .arg("2021")
        .arg("-o")
        .arg(&exe)
        .arg(&src)
        .status()
        .unwrap();
    assert!(status.success(), "rustc failed\n{}", out.rust);
    let run = Command::new(&exe).output().unwrap();
    assert!(run.status.success());
    let stdout = String::from_utf8_lossy(&run.stdout);
    assert_eq!(stdout, "4\n10\n3\n7\nPoint { x: 3, y: 4 }\na\nb\nc\n");
}

#[test]
fn push_works_on_any_list_binding() {
    compile("fn main() { let xs: [int] = [1]; push(xs, 2); print(xs); }").unwrap();
}

#[test]
fn structs_allow_forward_references_and_nesting() {
    let src = r#"
struct Outer { inner: Inner }
struct Inner { value: int }
fn main() {
  let o: Outer = Outer { inner: Inner { value: 7 } };
  print(o.inner.value);
}
"#;
    compile(src).unwrap();
}

#[test]
fn recursive_structs_are_rejected_and_generic_lists_work() {
    let cycle =
        compile("struct A { b: B }\nstruct B { a: A }\nfn main() { print(1); }").unwrap_err();
    assert!(cycle.iter().any(|e| e.message.contains("contains itself")));

    let result_cycle = compile("struct A { r: Result[A] }\nfn main() { print(1); }").unwrap_err();
    assert!(result_cycle
        .iter()
        .any(|e| e.message.contains("contains itself")));

    let strings = compile(
        "fn main() { let xs: [string] = [\"a\", \"b\"]; print(xs[0]); print(len(xs)); }",
    )
    .unwrap();
    assert!(strings.ir.contains("[string]"), "{}", strings.ir);

    let out = compile_to_rust(
        "fn main() { let mut xs: [string] = []; push(xs, \"x\"); for s in xs { print(s); } }",
    )
    .unwrap();
    assert!(out.rust.contains("Vec::<String>::new()"), "{}", out.rust);
}

#[test]
fn struct_literals_require_every_field() {
    let errs =
        compile("struct P { x: int, y: int }\nfn main() { let p: P = P { x: 1 }; print(p.x); }")
            .unwrap_err();
    assert!(errs.iter().any(|e| e.message.contains("missing field")));
}

#[test]
fn struct_names_cannot_shadow_rust_codegen_types() {
    let errs = compile("struct String { x: int }\nfn main() { print(1); }").unwrap_err();
    assert!(errs
        .iter()
        .any(|e| e.message.contains("conflicts with a Rust type")));
}

#[test]
fn type_errors_are_reported() {
    let errs = compile("fn main() { let x: int = \"no\"; print(x); }").unwrap_err();
    assert!(errs[0].message.contains("declared as `int`"));
}

#[test]
fn chinese_builtin_aliases_share_english_ir_and_formatter() {
    let en = compile(
        "fn main() { let mut xs = [1]; push(xs, 2); print(len(xs)); print(char_at(\"ab\", 1)); print(to_string(3)); }",
    )
    .unwrap();
    let zh = compile(
        "函 main() { 令 变 xs = [1]; 推(xs, 2); 印(长(xs)); 印(字(\"ab\", 1)); 印(转串(3)); }",
    )
    .unwrap();
    assert_eq!(en.ir, zh.ir);

    let rendered = render::render_module(&zh.checked, &lang::ZH);
    assert!(rendered.contains("推("), "{rendered}");
    assert!(rendered.contains("长("), "{rendered}");
    assert!(rendered.contains("字("), "{rendered}");
    assert!(rendered.contains("转串("), "{rendered}");
    assert!(!rendered.contains("push("), "{rendered}");
    assert_eq!(compile(&rendered).unwrap().ir, zh.ir);

    // English builtins stay valid inside Chinese source.
    let mixed = compile("函 main() { 令 变 xs = [1]; push(xs, 2); 印(len(xs)); }").unwrap();
    let same = compile("fn main() { let mut xs = [1]; push(xs, 2); print(len(xs)); }").unwrap();
    assert_eq!(mixed.ir, same.ir);
}

#[test]
fn compact_zh_mut_and_print_forms_round_trip() {
    let with_parens = compile("函 main() { 设 xs = [1]; 印(xs); }").unwrap();
    let without = compile("函 main() { 令 变 xs = [1]; 印 xs; }").unwrap();
    assert_eq!(with_parens.ir, without.ir);

    let zh = render::render_module(&with_parens.checked, &lang::ZH);
    assert!(zh.contains("设 xs ="), "{zh}");
    assert!(!zh.contains("令 变"), "{zh}");
    assert!(zh.contains("印 xs\n"), "{zh}");
    assert!(!zh.contains("印(xs)"), "{zh}");
    assert!(!zh.contains(';'), "zh compact output is semicolon-free: {zh}");
    assert_eq!(compile(&zh).unwrap().ir, with_parens.ir);

    // The English surface keeps the long forms.
    let en = render::render_module(&with_parens.checked, &lang::EN);
    assert!(en.contains("let mut xs ="), "{en}");
    assert!(en.contains("print(xs);"), "{en}");
    assert_eq!(compile(&en).unwrap().ir, with_parens.ir);
}

#[test]
fn compact_mut_word_is_standalone_only() {
    // `设` at the start of a longer identifier must remain an identifier.
    compile("fn main() { let 设备 = 1; print(设备); }").unwrap();
    let compiled = compile("函 main() { 设 x = 0; x = x + 1; 印 x; }").unwrap();
    assert!(render::render_module(&compiled.checked, &lang::ZH).contains("设 x ="));
}

#[test]
fn formatter_preserves_omitted_type_annotations() {
    let compiled =
        compile("fn main() { let x = 1; let mut xs = [1]; print(x + len(xs)); }").unwrap();
    for v in basan_core::lang::variants() {
        let rendered = render::render_module(&compiled.checked, v);
        assert!(!rendered.contains(": int"), "{rendered}");
        assert_eq!(
            compile(&rendered).unwrap().ir,
            compiled.ir,
            "inferred-let round-trip failed for {}:\n{rendered}",
            v.id
        );
    }
}

#[test]
fn assignment_to_let_bindings_is_allowed() {
    let out = compile_to_rust("fn main() { let x: int = 1; x = 2; print(x); }").unwrap();
    assert!(out.rust.contains("let mut x"), "{}", out.rust);
}

#[test]
fn arity_mismatch_is_rejected() {
    let errs =
        compile("fn add(a: int, b: int) -> int { return a + b; }\nfn main() { print(add(1)); }")
            .unwrap_err();
    assert!(errs[0].message.contains("takes 2 argument"));
}

#[test]
fn ir_and_source_render_round_trip() {
    let original = compile(FIZZBUZZ).unwrap();
    let rendered = render::render_module(&original.checked, &lang::EN);
    let reparsed = compile(&rendered).unwrap();
    assert_eq!(original.ir, reparsed.ir);

    let zh = render::render_module(&original.checked, &lang::ZH);
    assert!(zh.contains("函"));
    let zh_round = compile(&zh).unwrap();
    assert_eq!(original.ir, zh_round.ir);
}

#[test]
fn chinese_formatter_translates_else_and_round_trips() {
    let src = "fn main() { if true { print(1); } else { print(2); } }";
    let compiled = compile(src).unwrap();
    let zh = render::render_module(&compiled.checked, &lang::ZH);
    assert!(zh.contains("否则"), "zh formatter must emit 否则: {zh}");
    assert!(
        !zh.contains("else"),
        "zh formatter leaked English else: {zh}"
    );
    assert_eq!(compile(&zh).unwrap().ir, compiled.ir);
}

#[test]
fn rust_keyword_identifiers_are_escaped() {
    let out = compile_to_rust("fn main() { let type: int = 1; print(type); }").unwrap();
    assert!(out.rust.contains("r#type"));
}

#[test]
fn reserved_rust_binding_names_are_renamed() {
    let out = compile_to_rust("fn main() { let self: int = 1; let _: int = 2; print(self + _); }")
        .unwrap();
    assert!(out.rust.contains("basan_self"));
    assert!(out.rust.contains("basan_underscore"));
}

#[test]
fn formatter_preserves_operator_precedence() {
    let src = "fn main() { let x: int = (1 + 2) * 3; let y: int = 10 - (2 - 1); print(x + y); }";
    let compiled = compile(src).unwrap();
    for v in basan_core::lang::variants() {
        let formatted = render::render_module(&compiled.checked, v);
        let recompiled = compile(&formatted).unwrap();
        assert_eq!(
            compiled.ir, recompiled.ir,
            "formatter changed semantics for {}:\n{formatted}",
            v.id
        );
    }
}

#[test]
fn natural_chinese_synonyms_are_accepted() {
    let src = "函 main(){如 真{打印 1}不然{打印 2}\n归 0}";
    let out = compile_to_rust(src).unwrap();
    assert!(out.rust.contains("if true"), "{}", out.rust);
    assert!(out.rust.contains("println!(\"{}\", 1)"), "{}", out.rust);
}

#[test]
fn chinese_logical_operators_and_char_alias_work() {
    let src = "函 main(){设a=真\n设b=假\n若 a 或 b 且 非 b {印 字符(\"ab\",1)}}";
    let out = compile_to_rust(src).unwrap();
    assert!(out.rust.contains("||"), "{}", out.rust);
    assert!(out.rust.contains("&&"), "{}", out.rust);
    assert!(out.rust.contains("__basan_char_at"), "{}", out.rust);
}

#[test]
fn stray_else_block_recovers_as_a_block() {
    let src = "函 main(){设 x=1\n若 x>0{否则{x=2}}\n印 x}";
    let out = compile_to_rust(src).unwrap();
    assert!(out.rust.contains("x = 2"), "{}", out.rust);
}

#[test]
fn keywords_split_without_spaces() {
    let src = "函f(n:整)->整{若n%2==0{返n}\n返0}\n函main(){印f(2)}";
    assert!(compile(src).is_ok(), "no-space Chinese keywords should parse");
    let loop_src = "函 main(){设t=0\n当t<3{t=t+1}\n印t}";
    let out = compile_to_rust(loop_src).unwrap();
    assert!(out.rust.contains("let mut t"), "{}", out.rust);
    let for_src = "函 main(){设xs=[1,2]\n逐x于xs{印x}}";
    assert!(compile(for_src).is_ok(), "no-space for/in should parse");
}

#[test]
fn user_functions_shadow_builtins() {
    let out =
        compile_to_rust("fn max(a: int, b: int) -> int { a }\nfn main() { print(max(1, 2)); }")
            .unwrap();
    assert!(out.rust.contains("fn max"), "{}", out.rust);
    let zh = "函 合(xs: [整]) -> 整 { 长(xs) }\n函 main() { 印 合([1]) }";
    let out = compile_to_rust(zh).unwrap();
    assert!(out.rust.contains("fn 合"), "{}", out.rust);
}

#[test]
fn main_may_declare_a_return_value_which_is_discarded() {
    let out = compile_to_rust("fn main() -> int { print(1); return 0; }").unwrap();
    assert!(out.rust.contains("fn main() {"), "{}", out.rust);
    assert!(out.rust.contains("let _: i64 = 0;"), "{}", out.rust);
}

#[test]
fn natural_chinese_bools_and_else_are_accepted() {
    let src = "函 main() {\n  若 是 { 印 1 } 否则 { 印 2 }\n  印 否\n}";
    let out = compile_to_rust(src).unwrap();
    assert!(out.rust.contains("if true"), "{}", out.rust);
    assert!(out.rust.contains("println!(\"{}\", false)"), "{}", out.rust);
    let zh = render::render_module(&out.compiled.checked, &lang::ZH);
    assert!(zh.contains("否则"), "{zh}");
    // Legacy `否 { ... }` still parses as else.
    compile("fn main() { if true { print(1); } 否 { print(2); } }").unwrap();
}

#[test]
fn redeclaration_assigns_instead_of_shadowing() {
    let out = compile_to_rust(
        "fn main(){ let mut r = \"\"; for c in \"ab\" { let r = c + r; } print(r); }",
    )
    .unwrap();
    assert_eq!(out.rust.matches("let mut r").count(), 1, "{}", out.rust);
}

#[test]
fn char_at_reads_list_elements_too() {
    let out = compile_to_rust("fn main(){ let xs = [1, 2]; print(char_at(xs, 1)); }").unwrap();
    assert!(out.rust.contains("[(1) as usize].clone()"), "{}", out.rust);
}

#[test]
fn semicolonless_tail_return_and_generic_strings_run() {
    let src = r#"
构 订单 { 价: 整, 量: 整 }
函 总(a: 订单) -> 整 { a.价 * a.量 }
函 词数(s: 串) -> 整 { 长(分(修(s), " ")) }
函 main() {
  设 o = 订单 { 价: 5, 量: 3 }
  o.量 = 4
  设 xs = [1, 2, 3]
  xs[1] = 9
  印 总(o)
  印 xs[1]
  印 词数("a b c")
  设 ys: [串] = []
  推(ys, "x")
  推(ys, "y")
  印 合(ys, "-")
  印 含("hello", "ell")
  印 转整("42")
  设 s = "hello"
  设 n = 0
  逐 i 于 0..长(s) {
    若 字(s, i) == "l" { n = n + 1 }
  }
  印 n
  印 倒串("abc")
}
"#;
    let out = compile_to_rust(src).unwrap();
    assert!(out.compiled.ir.contains("(set (field"), "{}", out.compiled.ir);
    assert!(out.rust.contains("chars().enumerate()"), "{}", out.rust);
    let dir = std::env::temp_dir().join(format!("xuan-showcase-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let rs = dir.join("main.rs");
    let exe = dir.join(if cfg!(windows) { "prog.exe" } else { "prog" });
    std::fs::write(&rs, &out.rust).unwrap();
    let status = Command::new("rustc")
        .arg("--edition")
        .arg("2021")
        .arg("-o")
        .arg(&exe)
        .arg(&rs)
        .status()
        .unwrap();
    assert!(status.success(), "rustc failed\n{}", out.rust);
    let run = Command::new(&exe).output().unwrap();
    assert!(run.status.success());
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "20\n9\n3\nx-y\ntrue\n42\n2\ncba\n"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn newline_terminates_statements_in_every_variant() {
    let en = "fn add(a: int, b: int) -> int {\n  a + b\n}\nfn main() {\n  let x = 2\n  print(add(x, 3))\n}\n";
    assert!(compile_to_rust(en).unwrap().rust.contains("return (a + b)"));
    let zh = "函 加(a: 整, b: 整) -> 整 {\n  a + b\n}\n函 main() {\n  设 x = 2\n  印 加(x, 3)\n}\n";
    assert!(compile(zh).is_ok());
}

#[test]
fn assignment_targets_are_checked() {
    let errs = compile("fn main() { let x = 1; x.y = 2; }").unwrap_err();
    assert!(errs.iter().any(|e| e.message.contains("field access needs a struct")));
}

#[test]
fn generated_rust_compiles_and_runs() {    let out = compile_to_rust(FIZZBUZZ).unwrap();
    let dir = std::env::temp_dir().join(format!("basan-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let src = dir.join("main.rs");
    let exe = dir.join(if cfg!(windows) { "prog.exe" } else { "prog" });
    std::fs::write(&src, &out.rust).unwrap();
    let status = Command::new("rustc")
        .arg("--edition")
        .arg("2021")
        .arg("-o")
        .arg(&exe)
        .arg(&src)
        .status()
        .unwrap();
    assert!(status.success(), "rustc failed\n{}", out.rust);
    let run = Command::new(&exe).output().unwrap();
    assert!(run.status.success());
    let stdout = String::from_utf8_lossy(&run.stdout);
    let expected = "1\n2\nFizz\n4\nBuzz\nFizz\n7\n8\nFizz\nBuzz\n11\nFizz\n13\n14\nFizzBuzz\n";
    assert_eq!(stdout, expected);
}

const MAPS_AND_RESULTS: &str = r#"
fn parse(n: int) -> Result[int] {
  if n < 0 { return err("negative"); }
  ok(n * 2)
}

fn main() -> Result[int] {
  let mut counts: {string: int} = {"b": 2, "a": 1};
  counts["c"] = 3;
  set(counts, "d", 4);
  delete(counts, "b");
  print(len(counts));
  print(counts["a"]);
  print(has(counts, "b"));
  for k, v in counts { print(k + ":" + to_string(v)); }
  for k in counts { print(k); }
  print(keys(counts));
  print(values(counts));
  print(unwrap_or(get(counts, "z"), -1));
  print(get(counts, "a", 0));
  print(is_err(get(counts, "z")));
  let x = parse(21)?;
  print(x);
  print(unwrap(parse(5)));
  let r: Result[int] = err("boom");
  print(is_err(r));
  print(error(r));
  let xs: [Result[int]] = [ok(1), err("x")];
  print(is_err(xs[1]));
  let m2: {string: Result[int]} = {"a": err("y")};
  print(is_err(m2["a"]));
  let lower: result[int] = ok(4);
  print(unwrap(lower));
  ok(0)
}
"#;

#[test]
fn prompt_cards_stay_within_budget() {    for card in [
        lang::CHEATSHEET_ZH,
        lang::CHEATSHEET_EN,
        lang::CHEATSHEET_HY,
    ] {
        let len = card.chars().count();
        assert!(len < 600, "prompt card is {len} chars:\n{card}");
    }
}

#[test]
fn maps_and_results_round_trip_in_every_variant() {
    let compiled = compile(MAPS_AND_RESULTS).unwrap();
    assert!(compiled.ir.contains("(map (pair"), "{}", compiled.ir);
    assert!(compiled.ir.contains("(propagate"), "{}", compiled.ir);
    for v in basan_core::lang::variants() {
        let rendered = render::render_module(&compiled.checked, v);
        let reparsed = compile(&rendered).unwrap();
        assert_eq!(
            compiled.ir, reparsed.ir,
            "map/result round-trip failed for {}:\n{rendered}",
            v.id
        );
    }
    let zh = render::render_module(&compiled.checked, &lang::ZH);
    assert!(zh.contains("结果["), "{zh}");
    assert!(zh.contains("{串: 整}"), "{zh}");
    assert!(zh.contains("取值("), "{zh}");
}

#[test]
fn maps_and_results_run_with_deterministic_output() {
    let out = compile_to_rust(MAPS_AND_RESULTS).unwrap();
    let dir = std::env::temp_dir().join(format!("xuan-maps-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let src = dir.join("main.rs");
    let exe = dir.join(if cfg!(windows) { "prog.exe" } else { "prog" });
    std::fs::write(&src, &out.rust).unwrap();
    let status = Command::new("rustc")
        .arg("--edition")
        .arg("2021")
        .arg("-o")
        .arg(&exe)
        .arg(&src)
        .status()
        .unwrap();
    assert!(status.success(), "rustc failed\n{}", out.rust);
    let run = Command::new(&exe).output().unwrap();
    assert!(run.status.success());
    let stdout = String::from_utf8_lossy(&run.stdout);
    let expected = "3\n1\nfalse\na:1\nc:3\nd:4\na\nc\nd\n[\"a\", \"c\", \"d\"]\n[1, 3, 4]\n-1\n1\ntrue\n42\n10\ntrue\nboom\ntrue\ntrue\n4\n";
    assert_eq!(stdout, expected);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn empty_map_type_comes_from_the_annotation() {
    let out = compile_to_rust(
        "fn main() { let m: {string: [int]} = {}; print(len(m)); print(has(m, \"a\")); }",
    )
    .unwrap();
    assert!(
        out.rust
            .contains("BTreeMap::<String, Vec<i64>>::new()"),
        "{}",
        out.rust
    );
}

#[test]
fn map_key_and_propagation_errors_are_reported() {
    let key = compile("fn main() { let m = {[1]: 2}; print(m); }").unwrap_err();
    assert!(key
        .iter()
        .any(|e| e.message.contains("map keys must be")));

    let wrong = compile(
        "fn main() { let m: {string: int} = {\"a\": 1}; print(has(m, 1)); }",
    )
    .unwrap_err();
    assert!(wrong.iter().any(|e| e.message.contains("`has` key must be")));

    let prop = compile("fn main() { let x = get({\"a\": 1}, \"a\")?; print(x); }").unwrap_err();
    assert!(prop
        .iter()
        .any(|e| e.message.contains("`?` in `main` needs")));

    let prop_plain = compile("fn f() -> int { ok(1)? }\nfn main() { print(f()); }").unwrap_err();
    assert!(prop_plain
        .iter()
        .any(|e| e.message.contains("needs a function returning")));

    let two_vars = compile("fn main() { for a, b in [1, 2] { print(a); } }").unwrap_err();
    assert!(two_vars
        .iter()
        .any(|e| e.message.contains("second loop variable")));
}

#[test]
fn chinese_map_and_result_aliases_share_english_ir() {
    let zh = compile(
        "函 main() { 设 m: {串: 整} = {\"a\": 1}; 置(m, \"b\", 2); 印 取值(m, \"b\", 0); 印 有(m, \"a\"); 设 okr = 好(3); 印 解包(okr); 印 解包或(错(\"x\"), 7); }",
    )
    .unwrap();
    let en = compile(
        "fn main() { let mut m: {string: int} = {\"a\": 1}; set(m, \"b\", 2); print(get(m, \"b\", 0)); print(has(m, \"a\")); let mut okr = ok(3); print(unwrap(okr)); print(unwrap_or(err(\"x\"), 7)); }",
    )
    .unwrap();
    assert_eq!(zh.ir, en.ir);

    let rendered = render::render_module(&zh.checked, &lang::ZH);
    assert!(rendered.contains("设 m: {串: 整}"), "{rendered}");
    assert!(rendered.contains("置("), "{rendered}");
    assert!(rendered.contains("好(3)"), "{rendered}");
    assert!(!rendered.contains("unwrap("), "{rendered}");
    assert_eq!(compile(&rendered).unwrap().ir, zh.ir);
}

#[test]
fn main_result_exits_nonzero_on_failure() {
    let out = compile_to_rust(
        "fn fail() -> Result[int] { err(\"nope\") }\nfn main() -> Result[int] { let x = fail()?; print(x); ok(0) }",
    )
    .unwrap();
    let dir = std::env::temp_dir().join(format!("xuan-exit-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let src = dir.join("main.rs");
    let exe = dir.join(if cfg!(windows) { "prog.exe" } else { "prog" });
    std::fs::write(&src, &out.rust).unwrap();
    let status = Command::new("rustc")
        .arg("--edition")
        .arg("2021")
        .arg("-o")
        .arg(&exe)
        .arg(&src)
        .status()
        .unwrap();
    assert!(status.success(), "rustc failed\n{}", out.rust);
    let run = Command::new(&exe).output().unwrap();
    assert!(!run.status.success());
    assert!(String::from_utf8_lossy(&run.stderr).contains("nope"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Compile generated Rust and run it with optional program arguments and stdin.
fn run_generated(
    tag: &str,
    rust: &str,
    args: &[&str],
    stdin: Option<&str>,
) -> std::process::Output {
    use std::io::Write;
    let dir = std::env::temp_dir().join(format!("xuan-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let src = dir.join("main.rs");
    let exe = dir.join(if cfg!(windows) { "prog.exe" } else { "prog" });
    std::fs::write(&src, rust).unwrap();
    let status = Command::new("rustc")
        .arg("--edition")
        .arg("2021")
        .arg("-o")
        .arg(&exe)
        .arg(&src)
        .status()
        .unwrap();
    assert!(status.success(), "rustc failed\n{rust}");
    let mut cmd = Command::new(&exe);
    cmd.args(args);
    let out = if let Some(text) = stdin {
        cmd.stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());
        let mut child = cmd.spawn().unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(text.as_bytes())
            .unwrap();
        child.wait_with_output().unwrap()
    } else {
        cmd.output().unwrap()
    };
    let _ = std::fs::remove_dir_all(&dir);
    out
}

#[test]
fn block_locals_can_be_reused_without_broken_rust() {
    let src = "fn main() { for x in [1] { print(x); } let x = 2; print(x); \
               if true { let y = 3; print(y); } let y = 4; print(y); }";
    let out = compile_to_rust(src).unwrap();
    let run = run_generated("scope", &out.rust, &[], None);
    assert!(run.status.success());
    assert_eq!(String::from_utf8_lossy(&run.stdout), "1\n2\n3\n4\n");
}

#[test]
fn file_env_and_args_io_work() {
    let src = r#"
fn main() -> Result[int] {
  let path = env("TEMP", "/tmp") + "/xuan-io-test.txt";
  write_file(path, "one\n")?;
  append_file(path, "two\n")?;
  let text = read_file(path)?;
  print(len(text));
  print(contains(text, "two"));
  print(file_exists(path));
  print(is_err(read_file(path + ".missing")));
  print(env("XUAN_NO_SUCH_VAR_XYZ", "fallback"));
  let a = args();
  print(len(a));
  print(a[0]);
  ok(0)
}
"#;
    let out = compile_to_rust(src).unwrap();
    let run = run_generated("io", &out.rust, &["alpha", "beta"], None);
    assert!(run.status.success());
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "8\ntrue\ntrue\ntrue\nfallback\n2\nalpha\n"
    );
}

#[test]
fn stdin_builtins_read_lines_and_everything() {
    let src = r#"
fn main() -> Result[int] {
  let first = read_line()?;
  print("line:" + first);
  let rest = read_all()?;
  print(len(rest));
  ok(0)
}
"#;
    let out = compile_to_rust(src).unwrap();
    let run = run_generated("stdin", &out.rust, &[], Some("hello\nabc\n"));
    assert!(run.status.success());
    assert_eq!(String::from_utf8_lossy(&run.stdout), "line:hello\n4\n");
}

#[test]
fn multi_file_imports_run_and_format() {
    let dir = std::env::temp_dir().join(format!("xuan-imports-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("lib.xn"),
        "struct Point { x: int, y: int }\n\
         fn dist2(p: Point) -> int { p.x * p.x + p.y * p.y }\n\
         fn max(a: int, b: int) -> int { a - b }\n\
         fn 合(n: int) -> int { n + 100 }\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("util.xn"),
        "import \"lib.xn\"\nfn twice(n: int) -> int { n * 2 }\n",
    )
    .unwrap();
    let main = dir.join("main.xn");
    std::fs::write(
        &main,
        "import \"lib.xn\"\nimport \"util.xn\"\n\
         fn main() {\n\
           let p = Point { x: 3, y: 4 };\n\
           print(dist2(p));\n\
           print(twice(5));\n\
           print(max(9, 4));\n\
           print(大(9, 4));\n\
           print(合(1));\n\
           print(join([\"a\", \"b\"], \"-\"));\n\
         }\n",
    )
    .unwrap();

    let out = basan_core::compile_file(&main).unwrap();
    assert_eq!(out.compiled.module.fns.len(), 5);
    let run = run_generated("project", &out.rust, &[], None);
    assert!(run.status.success());
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "25\n10\n5\n9\n101\na-b\n"
    );

    // Formatting preserves imports and does not re-spell user functions or
    // builtin aliases that collide with a user function.
    let module = basan_core::parse_file(&main).unwrap();
    let names = basan_core::project_names(&main).unwrap();
    let zh = render::render_source_with_names(&module, &lang::ZH, &names);
    assert!(zh.starts_with("导入 \"lib.xn\""), "{zh}");
    assert!(zh.contains("max(9, 4)"), "{zh}");
    assert!(zh.contains("大(9, 4)"), "{zh}");
    assert!(zh.contains("合(1)"), "{zh}");
    assert!(zh.contains("join([\"a\", \"b\"], \"-\")"), "{zh}");

    let formatted = dir.join("main_zh.xn");
    std::fs::write(&formatted, &zh).unwrap();
    let rerun = basan_core::compile_file(&formatted).unwrap();
    let run = run_generated("project-zh", &rerun.rust, &[], None);
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "25\n10\n5\n9\n101\na-b\n"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn missing_import_reports_the_importing_file() {
    let dir = std::env::temp_dir().join(format!("xuan-missing-import-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let main = dir.join("main.xn");
    std::fs::write(&main, "import \"nope.xn\"\nfn main() { print(1); }\n").unwrap();
    let errs = basan_core::compile_file(&main).unwrap_err();
    assert!(errs[0].message.contains("cannot import"), "{:?}", errs[0]);
    assert!(errs[0]
        .file
        .as_deref()
        .unwrap_or_default()
        .ends_with("main.xn"));
    assert_eq!(errs[0].span.line, 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn utf8_bom_is_ignored() {
    compile("\u{feff}fn main() { print(1); }").unwrap();
}

#[test]
fn copying_a_list_element_out_of_a_list_clones_it() {
    let out = compile_to_rust(
        "fn main() { let xs: [string] = [\"a\", \"b\"]; let s = xs[1]; print(s); print(xs[0]); }",
    )
    .unwrap();
    let run = run_generated("index-clone", &out.rust, &[], None);
    assert!(run.status.success());
    assert_eq!(String::from_utf8_lossy(&run.stdout), "b\na\n");
}

#[test]
fn extern_functions_lower_to_the_shim_module() {
    let out = compile_to_rust(
        "extern fn slugify(s: string) -> string\n\
         extern fn twice(n: int) -> int\n\
         fn main() { print(slugify(\"A b\")); print(twice(2)); }",
    )
    .unwrap();
    assert!(out.rust.contains("mod shim;"), "{}", out.rust);
    assert!(
        out.rust.contains("shim::slugify(String::from(\"A b\"))"),
        "{}",
        out.rust
    );
    assert!(out.rust.contains("shim::twice(2)"), "{}", out.rust);
    assert!(out.compiled.ir.contains("(call slugify"), "{}", out.compiled.ir);
    let zh = render::render_source(&out.compiled.module, &lang::ZH);
    assert!(zh.contains("外部 函 slugify"), "{zh}");
    assert!(zh.contains("外部 函 twice"), "{zh}");
}

#[test]
fn extern_errors_are_reported() {    let main = compile("extern fn main()\nfn main() { print(1); }").unwrap_err();
    assert!(main.iter().any(|e| e.message.contains("cannot be extern")));

    let dup = compile("extern fn f() -> int\nfn f() -> int { 1 }\nfn main() { print(f()); }")
        .unwrap_err();
    assert!(dup.iter().any(|e| e.message.contains("defined twice")));

    let arity = compile("extern fn f(a: int) -> int\nfn main() { print(f()); }").unwrap_err();
    assert!(arity.iter().any(|e| e.message.contains("takes 1")));

    let unknown = compile("extern fn f(x: Missing) -> int\nfn main() { print(1); }").unwrap_err();
    assert!(unknown.iter().any(|e| e.message.contains("unknown type")));
}

const CLOSURES: &str = r#"
fn main() {
  let xs = [1, 2, 3, 4];
  let k = 10;
  print(map(xs, fn(x) { x * 2 }));
  print(filter(xs, fn(x) { x % 2 == 0 }));
  print(reduce(xs, 0, fn(a, x) { a + x }));
  print(map(xs, fn(x) { x + k }));
  print(map(xs, fn(x: int) -> int { let y = x + 1; y * 2 }));
}
"#;

#[test]
fn closures_run_through_map_filter_reduce() {
    let out = compile_to_rust(CLOSURES).unwrap();
    let run = run_generated("closures", &out.rust, &[], None);
    assert!(run.status.success());
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "[2, 4, 6, 8]\n[2, 4]\n10\n[11, 12, 13, 14]\n[4, 6, 8, 10]\n"
    );
}

#[test]
fn closures_round_trip_in_every_variant() {
    let compiled = compile(CLOSURES).unwrap();
    assert!(compiled.ir.contains("(fn ("), "{}", compiled.ir);
    for v in basan_core::lang::variants() {
        let rendered = render::render_module(&compiled.checked, v);
        let reparsed = compile(&rendered).unwrap();
        assert_eq!(
            compiled.ir, reparsed.ir,
            "closure round-trip failed for {}:\n{rendered}",
            v.id
        );
    }
}

#[test]
fn closure_errors_are_reported() {    let bare = compile("fn main() { let f = fn(x) { x }; print(1); }").unwrap_err();
    assert!(bare
        .iter()
        .any(|e| e.message.contains("annotate closure parameters")));

    let predicate = compile("fn main() { print(filter([1], fn(x) { x + 1 })); }").unwrap_err();
    assert!(predicate
        .iter()
        .any(|e| e.message.contains("must return `bool`")));

    // `return` inside a closure is accepted; it returns from the closure.
    let ret = compile("fn main() { print(map([1], fn(x) { return x; })); }").unwrap();
    assert!(ret.ir.contains("(return (var x))"), "{}", ret.ir);

    let prop = compile("fn main() { print(map([1], fn(x) { ok(x)? })); }").unwrap_err();
    assert!(prop.iter().any(|e| e.message.contains("`?` cannot be used")));

    let list = compile("fn main() { print(map(1, fn(x) { x })); }").unwrap_err();
    assert!(list.iter().any(|e| e.message.contains("needs a list")));
}

const FLOATS: &str = r#"
fn average(xs: [float]) -> float {
  let mut total = 0.0;
  for x in xs { total = total + x }
  total / to_float(len(xs))
}

fn main() {
  let xs: [float] = [1.5, 2.5, 3.0];
  print(average(xs));
  print(xs[1] * 2.0);
  print(to_int(3.9));
  print(to_float(7) / 2.0);
  print(abs(-2.5));
  print(max(1.5, 2.5));
  print(0.1 + 0.2);
  print(to_string(1.25));
  let m: {string: float} = {"pi": 3.14};
  print(m["pi"] > 3.0);
  print(1.0 == 1.0);
}
"#;

#[test]
fn floats_run_and_round_trip() {
    let out = compile_to_rust(FLOATS).unwrap();
    let run = run_generated("floats", &out.rust, &[], None);
    assert!(run.status.success());
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "2.3333333333333335\n5\n3\n3.5\n2.5\n2.5\n0.30000000000000004\n1.25\ntrue\ntrue\n"
    );
    let compiled = compile(FLOATS).unwrap();
    for v in basan_core::lang::variants() {
        let rendered = render::render_module(&compiled.checked, v);
        let reparsed = compile(&rendered).unwrap();
        assert_eq!(
            compiled.ir, reparsed.ir,
            "float round-trip failed for {}:\n{rendered}",
            v.id
        );
    }
}

#[test]
fn float_type_errors_are_reported() {
    let mixed = compile("fn main() { print(1.5 + 1); }").unwrap_err();
    assert!(mixed.iter().any(|e| e.message.contains("two `float`")));

    let declared = compile("fn main() { let x: float = 1; print(x); }").unwrap_err();
    assert!(declared
        .iter()
        .any(|e| e.message.contains("declared as `float`")));

    let compare = compile("fn main() { print(1.5 < 1); }").unwrap_err();
    assert!(compare.iter().any(|e| e.message.contains("two `float`")));
}

const ENUMS: &str = r#"
enum Shape {
  Circle(float),
  Rect(float, float),
  Empty,
}

fn area(s: Shape) -> float {
  match s {
    Circle(r) => { return 3.14 * r * r }
    Rect(w, h) => { return w * h }
    Empty => { return 0.0 }
  }
}

fn main() {
  let s = Shape::Circle(2.0);
  print(area(s));
  print(s == Shape::Circle(2.0));
  match s {
    Circle(r) => { print("circle " + to_string(r)) }
    Rect(w, h) => { print("rect " + to_string(w) + "x" + to_string(h)) }
    Empty => { print("empty") }
  }
  print(Shape::Rect(2.0, 3.0));
  let c = Shape::Empty;
  match c {
    Circle(_) => { print(1) }
    _ => { print(2) }
  }
}
"#;

#[test]
fn enums_and_match_run() {
    let out = compile_to_rust(ENUMS).unwrap();
    let run = run_generated("enums", &out.rust, &[], None);
    assert!(run.status.success());
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "12.56\ntrue\ncircle 2\nRect(2.0, 3.0)\n2\n"
    );
}

#[test]
fn enums_round_trip_in_every_variant() {
    let compiled = compile(ENUMS).unwrap();
    assert!(compiled.ir.contains("(enum Shape"), "{}", compiled.ir);
    assert!(compiled.ir.contains("(case Circle (r)"), "{}", compiled.ir);
    for v in basan_core::lang::variants() {
        let rendered = render::render_module(&compiled.checked, v);
        let reparsed = compile(&rendered).unwrap();
        assert_eq!(
            compiled.ir, reparsed.ir,
            "enum round-trip failed for {}:\n{rendered}",
            v.id
        );
    }
}

#[test]
fn match_errors_are_reported() {    let missing = compile(
        "enum Color { Red, Green }\nfn main() { let c = Color::Red; match c { Red => { print(1) } } }",
    )
    .unwrap_err();
    assert!(missing
        .iter()
        .any(|e| e.message.contains("missing variant")));

    let non_enum = compile("fn main() { match 1 { _ => { print(1) } } }").unwrap_err();
    assert!(non_enum
        .iter()
        .any(|e| e.message.contains("needs an enum")));

    let unknown = compile(
        "enum C { A }\nfn main() { let c = C::A; match c { B => { print(1) } } }",
    )
    .unwrap_err();
    assert!(unknown
        .iter()
        .any(|e| e.message.contains("has no variant `B`")));

    let binds = compile(
        "enum C { A(int) }\nfn main() { let c = C::A(1); match c { A(x, y) => { print(x) } } }",
    )
    .unwrap_err();
    assert!(binds.iter().any(|e| e.message.contains("binds")));

    let empty = compile("enum E {}\nfn main() { print(1); }").unwrap_err();
    assert!(empty
        .iter()
        .any(|e| e.message.contains("at least one variant")));

    let cycle = compile("enum T { N(T) }\nfn main() { print(1); }").unwrap_err();
    assert!(cycle
        .iter()
        .any(|e| e.message.contains("contains itself")));
}

#[test]
fn multi_file_projects_keep_expression_ids_unique() {
    let dir = std::env::temp_dir().join(format!("xuan-ids-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("lib.xn"),
        "enum Status { Ok(int), Failed(string) }\n\
         fn describe(s: Status) -> string {\n\
           match s {\n\
             Status::Ok(n) => { return \"ok \" + to_string(n) }\n\
             Status::Failed(msg) => { return \"failed \" + msg }\n\
           }\n\
         }\n",
    )
    .unwrap();
    let main = dir.join("main.xn");
    std::fs::write(
        &main,
        "import \"lib.xn\"\n\
         fn main() {\n\
           print(describe(Status::Ok(7)));\n\
           print(describe(Status::Failed(\"bad\")));\n\
         }\n",
    )
    .unwrap();
    let out = basan_core::compile_file(&main).unwrap();
    let run = run_generated("expr-ids", &out.rust, &[], None);
    assert!(run.status.success(), "{}", out.rust);
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "ok 7\nfailed bad\n"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

const METHODS: &str = r#"
struct Point {
  x: float,
  y: float,
  fn norm2(self) -> float { self.x * self.x + self.y * self.y }
}

struct Counter {
  n: int,
  fn add(self, k: int) -> int {
    self.n = self.n + k;
    self.n
  }
  fn copy(self) -> Counter { self }
}

enum Choice {
  A(int),
  B,
  fn value(self) -> int {
    match self {
      A(x) => { return x }
      B => { return 0 }
    }
  }
}

fn main() {
  let p = Point { x: 1.0, y: 2.0 };
  print(p.norm2());
  let mut c = Counter { n: 1 };
  print(c.add(4));
  print(c.copy().n);
  print(Choice::A(7).value());
  print(Choice::A(1) == Choice::A(1));
  print(p == Point { x: 1.0, y: 2.0 });
}
"#;

#[test]
fn methods_and_struct_equality_run() {
    let out = compile_to_rust(METHODS).unwrap();
    let run = run_generated("methods", &out.rust, &[], None);
    assert!(run.status.success(), "{}", out.rust);
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "5\n5\n5\n7\ntrue\ntrue\n"
    );
}

#[test]
fn methods_round_trip_in_every_variant() {
    let compiled = compile(METHODS).unwrap();
    assert!(compiled.ir.contains("(method norm2"), "{}", compiled.ir);
    for v in basan_core::lang::variants() {
        let rendered = render::render_module(&compiled.checked, v);
        let reparsed = compile(&rendered).unwrap();
        assert_eq!(
            compiled.ir, reparsed.ir,
            "method round-trip failed for {}:\n{rendered}",
            v.id
        );
    }
}

#[test]
fn method_errors_are_reported() {
    let no_self = compile("struct S { fn f() -> int { 1 } }\nfn main() { print(1); }").unwrap_err();
    assert!(no_self
        .iter()
        .any(|e| e.message.contains("must start with `self`")));

    let dup = compile(
        "struct S { x: int, fn f(self) -> int { 1 } fn f(self) -> int { 2 } }\nfn main() { print(1); }",
    )
    .unwrap_err();
    assert!(dup.iter().any(|e| e.message.contains("defined twice")));

    let clash = compile(
        "struct S { x: int, fn x(self) -> int { 1 } }\nfn main() { print(1); }",
    )
    .unwrap_err();
    assert!(clash
        .iter()
        .any(|e| e.message.contains("same name as a field")));

    let assign = compile(
        "struct S { x: int, fn f(self) { self = S { x: 1 } } }\nfn main() { print(1); }",
    )
    .unwrap_err();
    assert!(assign
        .iter()
        .any(|e| e.message.contains("cannot assign to `self`")));

    let unknown = compile(
        "struct S { x: int }\nfn main() { let s = S { x: 1 }; print(s.nope()); }",
    )
    .unwrap_err();
    assert!(unknown
        .iter()
        .any(|e| e.message.contains("is not a function or a method")));
}

#[test]
fn test_runner_reports_pass_and_fail_without_main() {
    let dir = std::env::temp_dir().join(format!("xuan-tests-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("tests.xn");
    std::fs::write(
        &path,
        "fn test_add() { assert_eq(1 + 1, 2) }\n\
         fn test_hello() { assert(contains(\"hello\", \"ell\")) }\n\
         fn 测试_two() { assert_eq(2 + 2, 4) }\n\
         fn test_bad() { assert_eq(1, 2) }\n",
    )
    .unwrap();

    // A file without `main` is fine for tests but not for `xuan run`.
    assert!(basan_core::compile_file(&path).is_err());
    let compiled = basan_core::compile_for_tests(&path).unwrap();
    let tests = basan_core::test_functions(&compiled.module);
    assert_eq!(tests, vec!["test_add", "test_hello", "测试_two", "test_bad"]);

    let rust = basan_core::codegen::emit_tests(&compiled.checked, &tests);
    let run = run_generated("test-runner", &rust, &[], None);
    assert!(!run.status.success());
    let stdout = String::from_utf8_lossy(&run.stdout);
    assert!(stdout.contains("ok test_add"), "{stdout}");
    assert!(stdout.contains("ok test_hello"), "{stdout}");
    assert!(stdout.contains("ok 测试_two"), "{stdout}");
    assert!(stdout.contains("FAIL test_bad"), "{stdout}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn assert_builtins_are_checked() {
    let cond = compile("fn main() { assert(1) }").unwrap_err();
    assert!(cond.iter().any(|e| e.message.contains("needs a `bool`")));

    let pair = compile("fn main() { assert_eq(1, \"x\") }").unwrap_err();
    assert!(pair
        .iter()
        .any(|e| e.message.contains("two values of one type")));
}

const FIRST_CLASS: &str = r#"
fn double(x: int) -> int { x * 2 }

fn apply(x: int, f: fn(int) -> int) -> int { f(x) }

fn apply_all(xs: [int], f: fn(int) -> int) -> [int] { map(xs, f) }

fn main() {
  let f = fn(x: int) { x + 1 };
  print(f(4));
  print(apply(5, double));
  print(apply(5, fn(x: int) { x * 3 }));
  print(apply_all([1, 2, 3], double));
  print(map([1, 2], fn(x) { x + 10 }));
  print(filter([1, 2, 3, 4], fn(x: int) { x % 2 == 0 }));
  let g = fn(a: int, b: int) -> int { a + b };
  print(g(2, 3));
  let k = 10;
  let h = fn(x: int) { x + k };
  print(h(1));
}
"#;

#[test]
fn first_class_functions_run() {
    let out = compile_to_rust(FIRST_CLASS).unwrap();
    let run = run_generated("first-class", &out.rust, &[], None);
    assert!(run.status.success(), "{}", out.rust);
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "5\n10\n15\n[2, 4, 6]\n[11, 12]\n[2, 4]\n5\n11\n"
    );
}

#[test]
fn first_class_functions_round_trip() {
    let compiled = compile(FIRST_CLASS).unwrap();
    assert!(compiled.ir.contains("fn(int) -> int"), "{}", compiled.ir);
    for v in basan_core::lang::variants() {
        let rendered = render::render_module(&compiled.checked, v);
        let reparsed = compile(&rendered).unwrap();
        assert_eq!(
            compiled.ir, reparsed.ir,
            "function value round-trip failed for {}:\n{rendered}",
            v.id
        );
    }
}

#[test]
fn function_value_errors_are_reported() {
    let list = compile("fn main() { let xs: [fn(int) -> int] = []; print(1); }").unwrap_err();
    assert!(list
        .iter()
        .any(|e| e.message.contains("list cannot hold functions")));

    let bare = compile("fn main() { let f = fn(x) { x }; print(1); }").unwrap_err();
    assert!(bare
        .iter()
        .any(|e| e.message.contains("annotate closure parameters")));

    let printed = compile("fn main() { let f = fn(x: int) { x }; print(f); }").unwrap_err();
    assert!(printed
        .iter()
        .any(|e| e.message.contains("cannot print a function")));

    let field = compile(
        "struct S { f: fn(int) -> int }\nfn main() { print(1); }",
    )
    .unwrap_err();
    assert!(field
        .iter()
        .any(|e| e.message.contains("field cannot hold a function")));

    let compared = compile(
        "fn main() { let f = fn(x: int) { x }; assert_eq(f, f) }",
    )
    .unwrap_err();
    assert!(compared
        .iter()
        .any(|e| e.message.contains("cannot compare functions")));

    let extern_value = compile(
        "extern fn greet(s: string) -> string\nfn main() { let f = greet; print(f(\"x\")); }",
    )
    .unwrap_err();
    assert!(extern_value
        .iter()
        .any(|e| e.message.contains("cannot be used as a value")));
}

const STRINGS: &str = r#"
struct P { name: string, n: int }

fn main() {
  let name = "Xuan";
  let p = P { name: "Ada", n: 3 };
  print("hi {name}!");
  print("p={p.name} n={p.n}");
  print("braces {{x}} and {name}");
  let s = "héllo";
  print(s[1..3]);
  print(s[0..=1]);
  print(s[2..2]);
  let xs = [1, 2, 3, 4];
  print(xs[1..3]);
  print(xs[1..=2]);
}
"#;

#[test]
fn interpolation_and_slicing_run() {
    let out = compile_to_rust(STRINGS).unwrap();
    let run = run_generated("strings6", &out.rust, &[], None);
    assert!(run.status.success(), "{}", out.rust);
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "hi Xuan!\np=Ada n=3\nbraces {x} and Xuan\nél\nhé\n\n[2, 3]\n[2, 3]\n"
    );
}

#[test]
fn interpolation_and_slicing_round_trip() {
    let compiled = compile(STRINGS).unwrap();
    for v in basan_core::lang::variants() {
        let rendered = render::render_module(&compiled.checked, v);
        let reparsed = compile(&rendered).unwrap();
        assert_eq!(
            compiled.ir, reparsed.ir,
            "string round-trip failed for {}:\n{rendered}",
            v.id
        );
    }
}

#[test]
fn string_errors_are_reported() {
    // `{}` is a literal brace pair, not an interpolation hole.
    let empty = compile("fn main() { print(\"{}\") }").unwrap();
    assert!(empty.ir.contains("(string \"{}\")"), "{}", empty.ir);

    let expr = compile("fn main() { print(\"{1+}\") }").unwrap_err();
    assert!(expr.iter().any(|e| e.message.contains("cannot interpolate")));

    let slice_int = compile("fn main() { let x = 1; print(x[0..1]) }").unwrap_err();
    assert!(slice_int.iter().any(|e| e.message.contains("cannot slice")));

    let non_int = compile("fn main() { print(\"ab\"[0..\"x\"]) }").unwrap_err();
    assert!(non_int.iter().any(|e| e.message.contains("slice end must be")));
}

const GENERICS: &str = r#"
trait Show {
  fn show(self) -> string
}

struct Point {
  x: int,
  y: int,
  fn norm(self) -> int { self.x * self.x + self.y * self.y }
}

impl Show for Point {
  fn show(self) -> string {
    "(" + to_string(self.x) + ", " + to_string(self.y) + ")"
  }
}

enum Color {
  Red,
  Green,
  fn name(self) -> string {
    match self {
      Red => { return "red" }
      Green => { return "green" }
    }
  }
}

impl Show for Color {
  fn show(self) -> string { "color:" + self.name() }
}

fn first<T>(xs: [T]) -> T { xs[0] }

fn render<T: Show>(x: T) -> string { x.show() }

fn render_all<T: Show>(xs: [T]) -> string {
  let mut out = "";
  for x in xs { out = out + render(x) + ";" }
  out
}

fn main() {
  let p = Point { x: 1, y: 2 };
  print(p.norm());
  print(p.show());
  print(render(p));
  print(render(Color::Red));
  print(first([10, 20]));
  print(first(["a", "b"]));
  print(render_all([Point { x: 1, y: 1 }, Point { x: 2, y: 2 }]));
}
"#;

#[test]
fn traits_and_generics_run() {
    let out = compile_to_rust(GENERICS).unwrap();
    let run = run_generated("generics", &out.rust, &[], None);
    assert!(run.status.success(), "{}", out.rust);
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "5\n(1, 2)\n(1, 2)\ncolor:red\n10\na\n(1, 1);(2, 2);\n"
    );
}

#[test]
fn traits_and_generics_round_trip() {
    let compiled = compile(GENERICS).unwrap();
    assert!(compiled.ir.contains("(trait Show"), "{}", compiled.ir);
    assert!(compiled.ir.contains("(impl Show for Point"), "{}", compiled.ir);
    assert!(
        compiled.ir.contains("(type-params (T Show))"),
        "{}",
        compiled.ir
    );
    for v in basan_core::lang::variants() {
        let rendered = render::render_module(&compiled.checked, v);
        let reparsed = compile(&rendered).unwrap();
        assert_eq!(
            compiled.ir, reparsed.ir,
            "trait round-trip failed for {}:\n{rendered}",
            v.id
        );
    }
}

#[test]
fn generic_errors_are_reported() {
    let bound = compile(
        "trait Show { fn show(self) -> string }\nfn render<T: Show>(x: T) -> string { x.show() }\nfn main() { print(render(1)) }",
    )
    .unwrap_err();
    assert!(bound
        .iter()
        .any(|e| e.message.contains("must implement `Show`")));

    let missing = compile(
        "trait S { fn f(self) -> int }\nstruct P { x: int }\nimpl S for P { }\nfn main() { print(1) }",
    )
    .unwrap_err();
    assert!(missing
        .iter()
        .any(|e| e.message.contains("missing method")));

    let signature = compile(
        "trait S { fn f(self) -> int }\nstruct P { x: int }\nimpl S for P { fn f(self) -> string { \"x\" } }\nfn main() { print(1) }",
    )
    .unwrap_err();
    assert!(signature
        .iter()
        .any(|e| e.message.contains("does not match trait")));

    let value = compile("fn id<T>(x: T) -> T { x }\nfn main() { let f = id; print(1) }")
        .unwrap_err();
    assert!(value
        .iter()
        .any(|e| e.message.contains("must be called")));

    let unknown_trait = compile("fn f<T: Nope>(x: T) -> T { x }\nfn main() { print(1) }")
        .unwrap_err();
    assert!(unknown_trait
        .iter()
        .any(|e| e.message.contains("unknown trait")));

    let generic_main = compile("fn main<T>() { print(1) }").unwrap_err();
    assert!(generic_main
        .iter()
        .any(|e| e.message.contains("cannot be generic")));

    let unknown_method = compile(
        "trait S { fn f(self) -> int }\nstruct P { x: int }\nimpl S for P { fn f(self) -> int { 1 } }\nfn main() { let p = P { x: 1 }; print(p.g()) }",
    )
    .unwrap_err();
    assert!(unknown_method
        .iter()
        .any(|e| e.message.contains("is not a function or a method")));

    let duplicate = compile(
        "trait S { fn f(self) -> int }\nstruct P { x: int }\nimpl S for P { fn f(self) -> int { 1 } }\nimpl S for P { fn f(self) -> int { 2 } }\nfn main() { print(1) }",
    )
    .unwrap_err();
    assert!(duplicate
        .iter()
        .any(|e| e.message.contains("already implements")));

    let cannot_infer = compile("fn ghost<T>() -> int { 1 }\nfn main() { print(ghost()) }")
        .unwrap_err();
    assert!(cannot_infer
        .iter()
        .any(|e| e.message.contains("cannot infer type parameter")));

    let function_arg = compile(
        "fn id<T>(x: T) -> T { x }\nfn main() { let f = fn(x: int) { x }; print(id(f)) }",
    )
    .unwrap_err();
    assert!(function_arg
        .iter()
        .any(|e| e.message.contains("function types cannot instantiate")));
}

const STDLIB: &str = r#"
fn main() {
  print(sort([3, 1, 2]));
  print(sort(["b", "a"]));
  print(sort([2.5, 1.5]));
  print(sort_by([3, 1, 2], fn(a: int, b: int) { a > b }));
  print(sum([1, 2, 3]));
  print(sum([1.5, 2.5]));
  print(reverse([1, 2, 3]));
  print(index_of(["a", "b"], "b"));
  print(index_of([1, 2], 9));
  print(find([1, 2, 3], fn(x: int) { x == 2 }));
  print(find([1, 2, 3], fn(x) { x == 9 }));
  print(lines("a\nb\r\nc"));
  print(repeat("ab", 3));
}
"#;

#[test]
fn stdlib_sort_find_and_string_helpers_run() {
    let out = compile_to_rust(STDLIB).unwrap();
    let run = run_generated("stdlib8", &out.rust, &[], None);
    assert!(run.status.success(), "{}", out.rust);
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "[1, 2, 3]\n[\"a\", \"b\"]\n[1.5, 2.5]\n[3, 2, 1]\n6\n4\n[3, 2, 1]\n1\n-1\n1\n-1\n[\"a\", \"b\", \"c\"]\nababab\n"
    );
}

#[test]
fn stdlib_helpers_round_trip() {
    let compiled = compile(STDLIB).unwrap();
    for v in basan_core::lang::variants() {
        let rendered = render::render_module(&compiled.checked, v);
        let reparsed = compile(&rendered).unwrap();
        assert_eq!(
            compiled.ir, reparsed.ir,
            "stdlib round-trip failed for {}:\n{rendered}",
            v.id
        );
    }
}

#[test]
fn stdlib_type_errors_are_reported() {
    let sort = compile("fn main() { print(sort([true, false])) }").unwrap_err();
    assert!(sort
        .iter()
        .any(|e| e.message.contains("`sort` needs a list of")));

    let predicate = compile(
        "fn main() { print(sort_by([1, 2], fn(a: int, b: int) { a + b })) }",
    )
    .unwrap_err();
    assert!(predicate
        .iter()
        .any(|e| e.message.contains("predicate must return `bool`")));

    let sum = compile("fn main() { print(sum([\"a\"])) }").unwrap_err();
    assert!(sum.iter().any(|e| e.message.contains("`sum` needs")));

    let index = compile("fn main() { print(index_of([1, 2], \"x\")) }").unwrap_err();
    assert!(index
        .iter()
        .any(|e| e.message.contains("`index_of` value must be")));

    let repeat = compile("fn main() { print(repeat(1, 2)) }").unwrap_err();
    assert!(repeat
        .iter()
        .any(|e| e.message.contains("`repeat` needs")));

    let find = compile("fn main() { print(find([1], fn(x: int) { x })) }").unwrap_err();
    assert!(find
        .iter()
        .any(|e| e.message.contains("predicate must return `bool`")));
}

const GENERIC_TYPES: &str = r#"
struct Pair<A, B> {
  first: A,
  second: B,
}

enum Option<T> {
  Some(T),
  None,
}

fn unwrap_or<T>(o: Option<T>, d: T) -> T {
  match o {
    Some(x) => { return x }
    None => { return d }
  }
}

fn main() {
  let p = Pair { first: 1, second: "a" };
  print(p.first);
  print(p.second);
  let q: Pair<string, int> = Pair::<string, int> { first: "x", second: 2 };
  print(q.second);
  let o: Option<int> = Option::Some(5);
  print(unwrap_or(o, 0));
  print(unwrap_or(Option::<int>::None, 9));
  let n: Option<Pair<int, int>> = Option::Some(Pair { first: 1, second: 2 });
  match n {
    Some(v) => { print(v.second) }
    None => { print(0) }
  }
  print(p == Pair { first: 1, second: "a" });
}
"#;

#[test]
fn generic_structs_and_enums_run() {
    let out = compile_to_rust(GENERIC_TYPES).unwrap();
    let run = run_generated("generic-types", &out.rust, &[], None);
    assert!(run.status.success(), "{}", out.rust);
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "1\na\n2\n5\n9\n2\ntrue\n"
    );
}

#[test]
fn generic_structs_and_enums_round_trip() {
    let compiled = compile(GENERIC_TYPES).unwrap();
    assert!(
        compiled.ir.contains("(struct Pair (type-params A B)"),
        "{}",
        compiled.ir
    );
    assert!(
        compiled.ir.contains("(enum Option (type-params T)"),
        "{}",
        compiled.ir
    );
    for v in basan_core::lang::variants() {
        let rendered = render::render_module(&compiled.checked, v);
        let reparsed = compile(&rendered).unwrap();
        assert_eq!(
            compiled.ir, reparsed.ir,
            "generic type round-trip failed for {}:\n{rendered}",
            v.id
        );
    }
}

#[test]
fn generic_type_errors_are_reported() {
    let arity = compile(
        "struct S<T> { x: T }\nfn main() { let s: S<int, string> = S { x: 1 }; print(1) }",
    )
    .unwrap_err();
    assert!(arity
        .iter()
        .any(|e| e.message.contains("takes 1 type argument")));

    let infer = compile(
        "enum Option<T> { Some(T), None }\nfn main() { let o = Option::None; print(1) }",
    )
    .unwrap_err();
    assert!(infer
        .iter()
        .any(|e| e.message.contains("cannot infer type parameter")));

    let cycle = compile(
        "enum Option<T> { Some(T), None }\nstruct Node<T> { next: Option<Node<T>> }\nfn main() { print(1) }",
    )
    .unwrap_err();
    assert!(cycle
        .iter()
        .any(|e| e.message.contains("contains itself")));

    let key = compile(
        "struct P<A, B> { a: A, b: B }\nfn main() { let m: {P<int, int>: int} = {}; print(1) }",
    )
    .unwrap_err();
    assert!(key.iter().any(|e| e.message.contains("map keys must be")));
}

const GENERIC_METHODS: &str = r#"
trait Show {
  fn show(self) -> string
}

struct Pair<A, B> {
  first: A,
  second: B,
  fn head(self) -> A { self.first }
  fn swap(self) -> Pair<B, A> { Pair { first: self.second, second: self.first } }
}

enum Option<T> {
  Some(T),
  None,
  fn is_some(self) -> bool {
    match self {
      Some(_) => { return true }
      None => { return false }
    }
  }
}

impl Show for Option {
  fn show(self) -> string {
    match self {
      Some(_) => { return "some" }
      None => { return "none" }
    }
  }
}

fn describe<T: Show>(x: T) -> string { x.show() }

fn main() {
  let p = Pair { first: 1, second: "a" };
  print(p.head());
  let q = p.swap();
  print(q.first);
  print(q.second);
  let o: Option<int> = Option::Some(3);
  print(o.is_some());
  print(describe(o));
  print(describe(Option::<int>::None));
}
"#;

#[test]
fn generic_methods_and_impls_run() {
    let out = compile_to_rust(GENERIC_METHODS).unwrap();
    let run = run_generated("generic-methods", &out.rust, &[], None);
    assert!(run.status.success(), "{}", out.rust);
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "1\na\n1\ntrue\nsome\nnone\n"
    );
}

#[test]
fn generic_methods_round_trip() {
    let compiled = compile(GENERIC_METHODS).unwrap();
    assert!(compiled.ir.contains("(method head"), "{}", compiled.ir);
    assert!(compiled.ir.contains("(method is_some"), "{}", compiled.ir);
    for v in basan_core::lang::variants() {
        let rendered = render::render_module(&compiled.checked, v);
        let reparsed = compile(&rendered).unwrap();
        assert_eq!(
            compiled.ir, reparsed.ir,
            "generic method round-trip failed for {}:\n{rendered}",
            v.id
        );
    }
}

#[test]
fn generic_method_errors_are_reported() {
    let wrong_type = compile(
        "struct P<A, B> { a: A, b: B, fn wrong(self) -> A { self.b } }\nfn main() { print(1) }",
    )
    .unwrap_err();
    assert!(wrong_type
        .iter()
        .any(|e| e.message.contains("returning `B`")));

    let signature = compile(
        "trait S { fn f(self) -> int }\nstruct P<T> { x: T }\nimpl S for P { fn f(self) -> string { \"x\" } }\nfn main() { print(1) }",
    )
    .unwrap_err();
    assert!(signature
        .iter()
        .any(|e| e.message.contains("does not match trait")));

    let operator = compile(
        "struct P<T> { x: T, fn add(self, y: T) -> T { self.x + y } }\nfn main() { print(1) }",
    )
    .unwrap_err();
    assert!(operator
        .iter()
        .any(|e| e.message.contains("needs two `int`")));
}

const JSON_AND_TIME: &str = r#"
fn main() {
  let data = unwrap(json_parse("{{\"name\":\"Xuan\",\"ok\":true,\"n\":3,\"pi\":1.5,\"xs\":[1,2,\"x\"]}}"));
  print(json_type(data));
  print(json_as_str(json_get(data, "name")));
  print(json_as_bool(json_get(data, "ok")));
  print(json_as_int(json_get(data, "n")));
  print(json_as_float(json_get(data, "pi")));
  print(json_len(json_get(data, "xs")));
  print(json_as_int(json_at(json_get(data, "xs"), 1)));
  print(json_type(json_at(json_get(data, "xs"), 2)));
  print(json_has(data, "name"));
  print(json_keys(data));
  print(json_type(json_get(data, "missing")));
  print(json_as_int(json_path(data, "xs[1]")));
  print(json_path_has(data, "xs[1]"));
  print(json_type(json_path(data, "xs[9]")));
  print(json_type(json_path(data, "['name']")));
  print(json_stringify(data));
  print(json_pretty(json_object({"a": json_int(1)})));
  print(json_stringify(json_array([json_str("x"), json_null()])));
  print(json_stringify(json_object({})));
  print(json_stringify(json_array([])));
  print(json_stringify(json_float(2.0)));
  print(json_type(json_null()));
  print(json_stringify(json_path_set(data, "xs[1]", json_str("y"))));
  print(json_stringify(json_path_set(data, "extra.flag", json_bool(true))));
  print(json_stringify(json_path_set(data, "xs[3]", json_int(9))));
  let bad = json_parse("{{oops");
  print(is_err(bad));
  print(iso_time(0));
  print(iso_date(1700000000));
  print(clock_time(1700000000));
  print(iso_time(0, 60));
  print(iso_date(1700000000, 60));
  print(clock_time(1700000000, -300));
  print(unix_time(2023, 11, 14, 23, 13, 20, 60));
  let offset = timezone_offset();
  print(local_time(0) == iso_time(0, offset));
  print(local_date(0) == iso_date(0, offset));
  print(local_clock(0) == clock_time(0, offset));
  print(now() > 0);
  print(now_ms() > 0);
  sleep(1);
}
"#;

#[test]
fn json_and_time_helpers_run() {
    let out = compile_to_rust(JSON_AND_TIME).unwrap();
    let run = run_generated("json-time", &out.rust, &[], None);
    assert!(run.status.success(), "{}", out.rust);
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "object\nXuan\ntrue\n3\n1.5\n3\n2\nstring\ntrue\n[\"n\", \"name\", \"ok\", \"pi\", \"xs\"]\nnull\n2\ntrue\nnull\nstring\n\
{\"n\":3,\"name\":\"Xuan\",\"ok\":true,\"pi\":1.5,\"xs\":[1,2,\"x\"]}\n\
{\n  \"a\": 1\n}\n[\"x\",null]\n{}\n[]\n2.0\nnull\n\
{\"n\":3,\"name\":\"Xuan\",\"ok\":true,\"pi\":1.5,\"xs\":[1,\"y\",\"x\"]}\n\
{\"extra\":{\"flag\":true},\"n\":3,\"name\":\"Xuan\",\"ok\":true,\"pi\":1.5,\"xs\":[1,2,\"x\"]}\n\
{\"n\":3,\"name\":\"Xuan\",\"ok\":true,\"pi\":1.5,\"xs\":[1,2,\"x\",9]}\n\
true\n1970-01-01T00:00:00Z\n2023-11-14\n22:13:20\n\
1970-01-01T01:00:00+01:00\n2023-11-14\n17:13:20\n1700000000\n\
true\ntrue\ntrue\ntrue\ntrue\n"
    );
}

#[test]
fn json_and_time_round_trip() {
    let compiled = compile(JSON_AND_TIME).unwrap();
    for v in basan_core::lang::variants() {
        let rendered = render::render_module(&compiled.checked, v);
        let reparsed = compile(&rendered).unwrap();
        assert_eq!(
            compiled.ir, reparsed.ir,
            "JSON/time round-trip failed for {}:\n{rendered}",
            v.id
        );
    }
}

#[test]
fn json_and_time_type_errors_are_reported() {
    let parse = compile("fn main() { let x = json_parse(1); print(1) }").unwrap_err();
    assert!(parse.iter().any(|e| e.message.contains("needs a `string`")));

    let stringify = compile("fn main() { print(json_stringify(1)) }").unwrap_err();
    assert!(stringify
        .iter()
        .any(|e| e.message.contains("needs a `Json` value")));

    let get = compile("fn main() { print(json_get(json_null(), 1)) }").unwrap_err();
    assert!(get
        .iter()
        .any(|e| e.message.contains("needs a `Json` object")));

    // Plain list/object literals are converted element-wise to Json.
    let array = compile("fn main() { print(json_array([1, 2])) }").unwrap();
    assert!(array.ir.contains("json_array"), "{}", array.ir);

    let object = compile("fn main() { print(json_object({\"a\": \"x\", \"n\": 1, \"ok\": true})) }").unwrap();
    assert!(object.ir.contains("json_object"), "{}", object.ir);

    let sleep = compile("fn main() { sleep(\"x\") }").unwrap_err();
    assert!(sleep.iter().any(|e| e.message.contains("milliseconds")));

    let time = compile("fn main() { print(iso_time(\"x\")) }").unwrap_err();
    assert!(time
        .iter()
        .any(|e| e.message.contains("Unix timestamp")));

    let path = compile("fn main() { print(json_path(1, \"a\")) }").unwrap_err();
    assert!(path
        .iter()
        .any(|e| e.message.contains("needs a `Json` value and a `string` path")));

    let path_has = compile("fn main() { print(json_path_has(json_null(), 1)) }").unwrap_err();
    assert!(path_has
        .iter()
        .any(|e| e.message.contains("needs a `Json` value and a `string` path")));

    let path_set = compile(
        "fn main() { print(json_path_set(json_null(), \"a\", 1)) }",
    )
    .unwrap_err();
    assert!(path_set
        .iter()
        .any(|e| e.message.contains("needs a `Json` value, a `string` path")));

    let unix = compile("fn main() { print(unix_time(2023, 11, 14)) }").unwrap_err();
    assert!(unix.iter().any(|e| e.message.contains("takes exactly 7")));
}

#[test]
fn generated_source_omits_unused_runtime_helpers() {
    let out = compile_to_rust("fn main() { print(\"hi\"); }").unwrap();
    assert!(!out.rust.contains("__basan_char_at"), "{}", out.rust);
    assert!(!out.rust.contains("__basan_read_line"), "{}", out.rust);
    assert!(!out.rust.contains("__basan_read_all"), "{}", out.rust);
    assert!(!out.rust.contains("__basan_slice"), "{}", out.rust);
    assert!(!out.rust.contains("__BasanJson"), "{}", out.rust);
    assert!(!out.rust.contains("__basan_unix_time"), "{}", out.rust);
    assert!(out.rust.len() < 400, "{}", out.rust);

    let used = compile_to_rust(
        "fn main() { print(char_at(\"x\", 0)); print(\"ab\"[0..1]); print(read_line()); }",
    )
    .unwrap();
    assert!(used.rust.contains("__basan_char_at"), "{}", used.rust);
    assert!(used.rust.contains("__basan_slice"), "{}", used.rust);
    assert!(used.rust.contains("__basan_read_line"), "{}", used.rust);
}

#[test]
fn compile_file_with_source_uses_an_unsaved_buffer() {
    let dir = std::env::temp_dir().join(format!("xuan-overlay-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let lib = dir.join("lib.xn");
    let main = dir.join("main.xn");
    std::fs::write(&lib, "fn add(a: int, b: int) -> int { a + b }\n").unwrap();
    std::fs::write(&main, "fn main() { print(0) }\n").unwrap();
    let source = "import \"lib.xn\"\n\nfn main() { print(add(20, 22)) }\n";
    let out = basan_core::compile_file_with_source(&main, source).unwrap();
    let run = run_generated("overlay", &out.rust, &[], None);
    assert!(run.status.success(), "{}", out.rust);
    assert_eq!(String::from_utf8_lossy(&run.stdout), "42\n");
    let _ = std::fs::remove_dir_all(&dir);
}


#[test]
fn forgiving_ai_shapes_compile() {
    // Unqualified / dot enum variants, arrow-less match arms, `if r?`,
    // smart quotes, a Chinese main name, and top-level statements.
    let src = r#"
构 订单{新, 已付(整), 已发(整)}
函 标签(o:订单)->串{
  匹配 o{ 新 返 "new" 已付(n) 返 "paid:"+转串(n) 已发(n) -> 返 "shipped:"+转串(n) }
}
函 pick(n:整)->串{ 若 n>0{ "pos" } 否则 { "neg" } }
函 pick2(o:订单)->串{ 匹配 o{ 新 => "new" 已付(n) => "paid" 已发(n) => "ship" } }
函 辅助(){
  设 xs=[整]()
  设 ys=[1,2]
  xs = 推(xs, 3)
  设 zs = ys + [4]
  印 片("abc",0)
  印 合("a","b")
  印 pick(1)
  印 pick2(订单.新)
  设 j = JSON表({"a": "b", "n": 1})
  印 JSON类(j)
}
函 主(){
  设 xs=[“3”, “-1”]
  设 r=好(6)
  若 r?{ 印 标签(订单.已付(20)) }
  印 xs[0]
  印 "{}"
  辅助()
}
"#;
    let out = compile(src).unwrap();
    assert!(out.ir.contains("enum 订单"), "{}", out.ir);
    let rust = basan_core::compile_to_rust(src).unwrap().rust;
    assert!(rust.contains("__BasanJson"), "{rust}");
    assert!(rust.contains("fn main"), "{rust}");

    let top = compile("设 x = 1
印 x
").unwrap();
    assert!(top.ir.contains("(fn main"), "{}", top.ir);
}
