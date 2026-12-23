use basan_core::lang::{self, Keyword, Variant};
use basan_core::{compile, render};

use crate::target::Target;
use crate::tasks::Task;

const EXAMPLE: &str = r#"
struct Pair {
  left: int,
  right: int,
}

fn add(a: int, b: int) -> int { a + b }

fn main() {
  let mut nums = [1, 2, 3];
  push(nums, 4);
  let mut p = Pair { left: nums[0], right: len(nums) };
  p.right = p.right + 1;
  for n in nums { print(add(n, p.left) + p.right); }
  for c in "ab" { print(c); }
  let mut words: [string] = [];
  push(words, "hi");
  print(join(words, "-"));
}
"#;

fn keywords(v: &Variant) -> String {
    format!(
        "fn={} let={} mut={} if={} else={} while={} for={} in={} return={} break={} continue={} true={} false={} print={} struct={} int={} bool={} string={}",
        v.spell(Keyword::Fn),
        v.spell(Keyword::Let),
        v.spell(Keyword::Mut),
        v.spell(Keyword::If),
        v.spell(Keyword::Else),
        v.spell(Keyword::While),
        v.spell(Keyword::For),
        v.spell(Keyword::In),
        v.spell(Keyword::Return),
        v.spell(Keyword::Break),
        v.spell(Keyword::Continue),
        v.spell(Keyword::True),
        v.spell(Keyword::False),
        v.spell(Keyword::Print),
        v.spell(Keyword::Struct),
        v.spell(Keyword::TypeInt),
        v.spell(Keyword::TypeBool),
        v.spell(Keyword::TypeString),
    )
}

fn builtins(v: &Variant) -> String {
    if v.id == "zh" {
        "长=len, 转串=to_string, 字=char_at, 推=push (English names are also valid)".to_string()
    } else {
        "len, to_string, char_at, push".to_string()
    }
}

fn example(v: &Variant) -> String {
    let compiled = compile(EXAMPLE).expect("built-in prompt example must compile");
    render::render_module(&compiled.checked, v)
}

/// Present starting code in the variant under test when it is valid Xuan.
/// Invalid starting code is shown verbatim so the task can still pose a repair.
fn localize(code: &str, v: &Variant) -> String {
    match compile(code) {
        Ok(compiled) => render::render_module(&compiled.checked, v),
        Err(_) => code.to_string(),
    }
}

pub fn initial(task: &Task, target: Target, compact: bool, no_skeleton: bool) -> String {
    match target {
        Target::Xuan(v)
            if compact && !no_skeleton && v.id == "zh" && task.skeleton_zh.is_some() =>
        {
            xuan_initial_zh_skeleton(task)
        }
        Target::Xuan(v)
            if compact
                && v.id == "zh"
                && task.start_code.is_some()
                && matches!(task.kind.as_str(), "debug" | "modify") =>
        {
            xuan_initial_zh_edit(task, v)
        }
        Target::Xuan(v) if compact => xuan_initial_compact(task, v),
        Target::Xuan(v) => xuan_initial(task, v),
        Target::Rust => rust_initial(task),
    }
}

fn xuan_initial_zh_skeleton(task: &Task) -> String {
    let mut p = String::new();
    p.push_str("Write Xuan. Replace every `?` with code; keep other lines. Only the program, no fences.\n");
    p.push_str("Calls use parentheses (推(xs,v), 长(xs)); read elements with xs[i]; newline or `;` ends a statement; last expression returns.\n");
    p.push_str(task.skeleton_zh.as_deref().unwrap_or_default());
    push_feature_notes(&mut p, task);
    p
}

/// Feature syntax hints are charged on every prompt, so only the tags the task
/// actually needs are emitted. Keep each line short: the model only needs the
/// exact spelling, not a tutorial.
fn feature_notes(task: &Task) -> String {
    let mut parts: Vec<&str> = Vec::new();
    let has = |tag: &str| task.tags.iter().any(|t| t == tag);
    if has("maps") {
        parts.push("表: 设 m: {串:整} = {}; 置(m,k,v); 取值(m,k,0); 有(m,k); 删(m,k); 逐 k,v 于 m{}; 键(m); 值(m).");
    }
    if has("result") {
        parts.push("结果[整]: 好(n)/错(\"bad\"); 设 r=f()?; 若 成功(r){...}否则{...}; 解包(r). 结果/Result is builtin; never define it. 转整(s) is builtin too.");
    }
    if has("enums") {
        parts.push("枚举 E{ A B(整) }; construct E::A and E::B(2); 匹配 e{ E::A=>{...} E::B(x)=>{...} }.");
    }
    if has("generics") {
        parts.push("枚举 Option<T>{ Some(T) None }; 函 value_or<T>(o:Option<T>, d:T)->T{ 匹配 o{ Option::Some(x)=>x Option::None=>d } }; Option::<整>::None.");
    }
    if has("traits") {
        parts.push("特性 T{函 f(self)->串}; 实现 T for S{函 f(self)->串{\"x\"}}; 函 g<T:T>(x:T)->串{x.f()}.");
    }
    if has("closures") {
        parts.push("过滤(xs, 函(x){x%2==0}); 映射; 归约(xs,0,函(a,b){a+b}); 排序按(xs,函(a,b){a>b}); 查找(xs,函(x){x>7}) gives an index; 位置(xs,8) gives an index.");
    }
    if has("json") {
        parts.push("JSON: 解JSON(s)->结果[Json]; 解JSON为(T, s)->结果[T]; 解JSON为([T], s)->结果[[T]]; 串JSON(j); JSON类(j); JSON路径(j,p); JSON有路(j,p); JSON设路(j,p,v); JSON键(j); JSON整数/小数/文本/布尔/列/表; JSON转整/转浮/转串/转真假.");
    }
    if has("time") {
        parts.push("时间: call these builtins, do not define them: ISO时间(ts,off); ISO日期(ts,off); 时钟(ts,off); 时间戳(y,mo,d,h,mi,s,off).");
    }
    if has("strings") {
        parts.push("串: 词(s); 片(s,a,b); 重(s,n); 拼(a,b) 仅并两串或两列; 分行(s); 大写(s); 小写(s); 分(s,\" \"); 合(xs,sep) 并串列, not 拼.");
    }
    if has("methods") || has("struct") {
        parts.push("方法写在构内: 构 P{x:整 函 add(self,n:整)->整{self.x=self.x+n self.x}}; p.add(2).");
    }
    if has("io") {
        parts.push("IO: 参数() is [串] and excludes the program name. Append ? to every 读文件(p)/写文件(p,s) call; do not inspect the Result. Join output lines with 合(lines,\"\\n\") (not 拼). main()->结果[整]{...好(0)}. Raw path: `C:\\tmp\\f`.");
    }
    if has("imports") {
        parts.push("模块: 导入 \"stats.xn\" at top; imported functions and types are global, no prefix.");
    }
    if parts.is_empty() {
        String::new()
    } else {
        format!("Feature: {}\n", parts.join(" "))
    }
}

fn push_feature_notes(p: &mut String, task: &Task) {
    p.push_str(&feature_notes(task));
}

fn xuan_initial(task: &Task, v: &Variant) -> String {
    let mut p = String::new();
    p.push_str(
        "You are writing Xuan, a small statically typed experimental language that compiles to Rust.\n\
         Return ONLY a complete Xuan program. No markdown code fences, no explanation.\n\n",
    );
    p.push_str("Rules:\n");
    p.push_str("- One file, one literal `fn main() { ... }`. `;` or a newline ends statements; `{ }` blocks. Types: int, bool, string, `[T]`, struct names; no implicit conversions.\n");
    p.push_str("- `let x = e;` infers the type, `let x: T = e;` is explicit; locals are mutable, so `x = e;` and `push(xs, v)` need no `mut`.\n");
    p.push_str("- Conditions must be bool. `for i in a..b` excludes b; `a..=b` includes it. `for x in xs` walks a list; `for c in s` yields 1-char strings.\n");
    p.push_str("- `fn add(a: int, b: int) -> int { a + b }`; the last expression is returned. Omit `-> T` when nothing is returned; `main` may declare a return type and the value is discarded.\n");
    p.push_str("- Lists are homogeneous: `[1, 2, 3]`, `[\"a\"]`, `xs[0]`, `xs[0] = v`, `len(xs)`, `push(xs, v)`. Strings: `char_at(s, i)`, `split`, `join`, `trim`, `contains`, `reverse`, `to_int`.\n");
    p.push_str("- Structs: `struct P { x: int, y: int }`, `P { x: 1, y: 2 }`, `p.x`, `p.x = 2`; literals need every field.\n");
    p.push_str("- Operators: + - * / % == != < <= > >= && || !  (`+` also concatenates strings). Builtins: `print(x);`, `len`, `to_string`, `char_at`, `push`, `split`, `join`, `trim`, `contains`, `reverse`, `to_int`.\n\n");
    p.push_str(&format!(
        "Variant: {} ({}). Use exactly these keyword spellings:\n{}\nBuiltin spellings: {}\n",
        v.id,
        v.label,
        keywords(v),
        builtins(v)
    ));
    p.push_str("Valid example in this variant:\n");
    p.push_str(&example(v));
    p.push('\n');
    push_feature_notes(&mut p, task);
    p.push_str(&task_section(task, v));
    p
}

fn task_section(task: &Task, v: &Variant) -> String {
    let mut p = String::new();
    p.push_str(&format!("TASK: {} [{}]\n", task.title, task.kind));
    p.push_str(&task.spec);
    p.push('\n');
    if let Some(start) = &task.start_code {
        p.push_str("\nStarting code:\n");
        let rendered = localize(start, v);
        p.push_str(&rendered);
        if !rendered.ends_with('\n') {
            p.push('\n');
        }
        if task.kind == "debug" {
            p.push_str(
                "\nThe starting code has a bug. Fix it while keeping the required behavior.\n",
            );
        }
    }
    if !task.files.is_empty() {
        let example = task
            .files
            .iter()
            .take(2)
            .map(|name| format!("=== file: {name} ===\n<code>"))
            .collect::<Vec<_>>()
            .join("\n");
        p.push_str(&format!(
            "\nReturn every file, including all of: {}. Use exactly this shape and do not merge files or add labels:\n{}\nEntry: {}. Use only the documented builtins; do not invent helpers. Do not add a file header line inside the code.\n",
            task.files.join(", "),
            example,
            task.entry
        ));
    } else {
        p.push_str("\nOnly the program.\n");
    }
    p
}

fn xuan_initial_zh_edit(task: &Task, v: &Variant) -> String {
    let mut p = String::new();
    p.push_str("Fix this Xuan program. Keep the program only.\n");
    if !task.files.is_empty() {
        p.push_str(&format!(
            "Return every file with `=== file: NAME ===` markers. Files: {}.\n",
            task.files.join(", ")
        ));
    }
    p.push_str("Calls use (); newline or `;` ends a statement; last expression returns. Range 1..n excludes n; 1..=n includes it. Change at least one line.\n");
    push_feature_notes(&mut p, task);
    p.push_str("\n");
    p.push_str(&task_section(task, v));
    p
}

fn xuan_initial_compact_zh(task: &Task, v: &Variant) -> String {
    let mut p = String::new();
    p.push_str("Write Xuan. Use Chinese keywords, but keep the task's function and type names. Never redefine a builtin.\n");
    if !task.files.is_empty() {
        p.push_str(&format!(
            "Return every file with `=== file: NAME ===` markers. Files: {}.\n",
            task.files.join(", ")
        ));
    }
    p.push_str("函 f(xs:[整])->整{设 t=0 逐 x 于 xs{t=t+x} t} 函 main(){设 xs=[1,2] 印 f(xs)}\n");
    p.push_str("设 x=e; 若 c{}否则{}; 当 c{}; 逐 x 于 xs{}; 逐 i 于 1..=20 includes 20; 1..20 excludes 20; 返 e; 印 e; 构 P{x:整}; P{x:1}; p.x=2; xs[i]=v; 整 布 串 浮 空 [整] {串:整} 结果[整]; empty list needs a type: 设 xs: [串] = []; newline/`;` ends a statement; last expr returns.\n");
    p.push_str("长 推 字 分 合 转串 转整 修 含 词 片 拼 重 大写 小写 求和 排序 排序按 过滤 映射 归约 查找 位置 解包.\n");
    p.push_str("String loop: 逐 c 于 s { 印 c } visits one-character strings; reverse with 设 r=\"\" 逐 c 于 s { r=c+r } 返 r.\n");
    push_feature_notes(&mut p, task);
    p.push_str(&task_section(task, v));
    p
}

fn xuan_initial_compact(task: &Task, v: &Variant) -> String {
    if v.id == "zh" {
        return xuan_initial_compact_zh(task, v);
    }
    let mut p = String::new();
    p.push_str(&format!(
        "Write Xuan ({}). Return only the program, no fences or explanation. Use short names and compact blocks.\n",
        v.id
    ));
    p.push_str(if v.id == "hy" {
        lang::CHEATSHEET_HY
    } else {
        lang::CHEATSHEET_EN
    });
    p.push('\n');
    push_feature_notes(&mut p, task);
    p.push_str(&task_section(task, v));
    p
}

/// Prompt for a tool-enabled agent that writes files directly.
pub fn tools(task: &Task, target: Target, cli: &str) -> String {
    let mut p = String::new();
    let files = if task.files.is_empty() {
        "the files named by the task".to_string()
    } else {
        task.files.join(", ")
    };
    match target {
        Target::Rust => {
            let names: Vec<String> = task
                .files
                .iter()
                .map(|name| {
                    name.strip_suffix(".xn")
                        .map(|base| format!("{base}.rs"))
                        .unwrap_or_else(|| name.clone())
                })
                .collect();
            p.push_str("Build this Rust app (edition 2021, standard library only) in the current directory. Write the files with the write tool; do not return code in the reply.\n");
            p.push_str(&format!(
                "Files: {}. Entry: main.rs. Run `rustc --edition 2021 -O main.rs -o app.exe` and `app.exe {}`; fix until stdout is exact.\n",
                names.join(", "),
                task.args.join(" ")
            ));
            p.push_str("Use at most 6 tool calls; batch writes; end with one line: done: N tests, M runs.\n");
            p.push_str("Do not explore the repository; the task directory is self-contained.\n");
            p.push_str("- int means i64, string means String, [int] means Vec<i64>, print(x) means println!.\n");
        }
        Target::Xuan(v) => {
            let run_args = if task.args.is_empty() {
                String::new()
            } else {
                format!(" -- {}", task.args.join(" "))
            };
            p.push_str("Build this Xuan app in the current directory. Write the files with the write tool; do not return code in the reply.\n");
            p.push_str(&format!(
                "Files: {}. Entry: {}. Run `{} test {}` and `{} run {}{}`; fix the files until stdout is exact.\n",
                files, task.entry, cli, task.entry, cli, task.entry, run_args
            ));
            p.push_str("Use at most 6 tool calls; batch writes; end with one line: done: N tests, M runs.\n");
            p.push_str("Do not explore the repository; the task directory is self-contained. Use this card:\n");
            p.push_str(lang::CHEATSHEET_ZH);
            p.push('\n');
            p.push_str("Typed JSON example: 函 load(text: 串) -> 结果[[Item]] { 解JSON为([Item], text) }. Do not hand-parse JSON when a struct is available.\n");
            let _ = v;
        }
    }
    p.push_str(&task.spec);
    p.push('\n');
    if let Some(start) = &task.start_code {
        p.push_str("\nStarting files:\n");
        p.push_str(start);
        if !start.ends_with('\n') {
            p.push('\n');
        }
    }
    push_feature_notes(&mut p, task);
    p
}

pub fn tools_repair(task: &Task, target: Target, failure: &str, cli: &str) -> String {
    let mut p = String::new();
    p.push_str("The app in the current directory failed. Fix the files in place and rerun; do not return code in the reply.\n");
    let command = match target {
        Target::Rust => "`rustc --edition 2021 -O main.rs -o app.exe` and `app.exe`".to_string(),
        Target::Xuan(_) => format!("`{cli} test {}` and `{cli} run {}`", task.entry, task.entry),
    };
    p.push_str(&format!(
        "Run {command}. Use at most 3 tool calls; end with one line: done: N tests, M runs.\n"
    ));
    p.push_str("FAILURE:\n");
    let head = failure.lines().take(14).collect::<Vec<_>>().join("\n");
    p.push_str(&head);
    if !p.ends_with('\n') {
        p.push('\n');
    }
    p
}


pub fn repair(task: &Task, target: Target, code: &str, failure: &str, compact: bool) -> String {
    match target {
        Target::Xuan(v) if compact => xuan_repair_compact(task, v, code, failure),
        Target::Xuan(v) => xuan_repair(task, v, code, failure),
        Target::Rust => rust_repair(task, code, failure),
    }
}

fn xuan_repair(task: &Task, v: &Variant, code: &str, failure: &str) -> String {
    let mut p = String::new();
    p.push_str(
        "The Xuan program you wrote did not pass. Fix it and return the complete corrected program only, no fences or explanation.\n\n",
    );
    p.push_str(&format!("Variant keywords: {}\n\n", keywords(v)));
    p.push_str(&format!("TASK: {}\n{}\n", task.title, task.spec));
    p.push_str("\nFAILURE:\n");
    p.push_str(failure);
    if !failure.ends_with('\n') {
        p.push('\n');
    }
    p.push_str("\nPREVIOUS SOURCE:\n");
    p.push_str(code);
    if !code.ends_with('\n') {
        p.push('\n');
    }
    p.push_str("\nReturn the complete corrected program source only.\n");
    p
}

fn xuan_repair_compact(task: &Task, v: &Variant, code: &str, failure: &str) -> String {
    let mut_form = if v.compact {
        "设".to_string()
    } else {
        format!("{} {}", v.spell(Keyword::Let), v.spell(Keyword::Mut))
    };
    let print_form = if v.compact {
        format!("{} e;", v.spell(Keyword::Print))
    } else {
        format!("{}(e);", v.spell(Keyword::Print))
    };
    let mut p = String::new();
    p.push_str(
        "The Xuan program did not pass. Fix it and return the complete corrected program only, no fences or explanation.\n\n",
    );
    p.push_str(&format!(
        "Variant {}. Syntax: {} f(xs: [{}]) -> {} {{ ... }}; {} x = e; {} x = e; {} x {} xs; {} c {{ ... }} {} {{ ... }}; {} e;; {}; {} P {{ x: {} }}. List types are prefix [{}], never {}[]. Blocks no semicolon; statements do.\n\n",
        v.id,
        v.spell(Keyword::Fn),
        v.spell(Keyword::TypeInt),
        v.spell(Keyword::TypeInt),
        v.spell(Keyword::Let),
        mut_form,
        v.spell(Keyword::For),
        v.spell(Keyword::In),
        v.spell(Keyword::If),
        v.spell(Keyword::Else),
        v.spell(Keyword::Return),
        print_form,
        v.spell(Keyword::Struct),
        v.spell(Keyword::TypeInt),
        v.spell(Keyword::TypeInt),
        v.spell(Keyword::TypeInt),
    ));
    p.push_str(&format!("TASK: {}\n{}\n", task.title, task.spec));
    p.push_str(&feature_notes(task));
    p.push_str("\nFAILURE:\n");
    p.push_str(failure);
    if !failure.ends_with('\n') {
        p.push('\n');
    }
    p.push_str("\nPREVIOUS SOURCE:\n");
    p.push_str(code);
    if !code.ends_with('\n') {
        p.push('\n');
    }
    p.push_str("\nReturn the complete corrected program source only.\n");
    p
}

fn rust_initial(task: &Task) -> String {
    let mut p = String::new();
    p.push_str(
        "You are writing Rust (edition 2021) for a benchmark. Return ONLY a complete single-file Rust program. No markdown fences, no Cargo files, no explanation.\n\n",
    );
    p.push_str("Rules:\n");
    p.push_str("- Use only the Rust standard library; no external crates.\n");
    p.push_str("- Provide `fn main()`.\n");
    p.push_str("- Print exactly the requested output, one line at a time.\n");
    p.push_str("- The task description uses Xuan notation: int means i64, string means String, [int] means Vec<i64>, print(x) means println!, and push(xs, v) means xs.push(v).\n");
    p.push_str("- Struct definitions and field access translate directly to Rust.\n\n");
    p.push_str(&format!("TASK: {} [{}]\n", task.title, task.kind));
    p.push_str(&task.spec);
    p.push('\n');
    if let Some(start) = &task.rust_start {
        p.push_str("\nStarting Rust code:\n");
        p.push_str(start);
        if !start.ends_with('\n') {
            p.push('\n');
        }
        if task.kind == "debug" {
            p.push_str(
                "\nThe starting code has a bug. Fix it while keeping the required behavior.\n",
            );
        }
    }
    if task.files.is_empty() {
        p.push_str("\nReturn the complete Rust source only.\n");
    } else {
        let names: Vec<String> = task
            .files
            .iter()
            .map(|name| name.strip_suffix(".xn").map(|b| format!("{b}.rs")).unwrap_or_else(|| name.clone()))
            .collect();
        p.push_str(&format!(
            "\nReturn every file with `=== file: NAME ===` markers. Files: {}. Entry: main.rs. Use `mod` declarations.\n",
            names.join(", ")
        ));
    }
    p
}

fn rust_repair(task: &Task, code: &str, failure: &str) -> String {
    let mut p = String::new();
    p.push_str(
        "The Rust program you wrote did not pass. Fix it and return the complete corrected single-file Rust program only, no fences or explanation.\n\n",
    );
    p.push_str(&format!("TASK: {}\n{}\n", task.title, task.spec));
    p.push_str("\nFAILURE:\n");
    p.push_str(failure);
    if !failure.ends_with('\n') {
        p.push('\n');
    }
    p.push_str("\nPREVIOUS SOURCE:\n");
    p.push_str(code);
    if !code.ends_with('\n') {
        p.push('\n');
    }
    p.push_str("\nReturn the complete corrected Rust source only.\n");
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prompt_is_compact_and_localizes_builtins() {
        let task = crate::tasks::Task {
            id: "probe".to_string(),
            title: "Probe".to_string(),
            kind: "implement".to_string(),
            suite: "core".to_string(),
            tags: Vec::new(),
            spec: "Print 1.".to_string(),
            expected_lines: vec!["1".to_string()],
            start_code: None,
            fixture: None,
            rust_start: None,
            rust_fixture: None,
            skeleton_zh: None,
            max_attempts: 2,
            timeout_ms: 1000,
            args: Vec::new(),
            stdin: None,
            modules: Vec::new(),
            files: Vec::new(),
            entry: "candidate.xn".to_string(),
        };
        for v in basan_core::lang::variants() {
            let p = xuan_initial(&task, v);
            assert!(
                p.chars().count() < 2200,
                "{} prompt grew to {} chars",
                v.id,
                p.chars().count()
            );
            let start = p.find("Valid example in this variant:\n").unwrap();
            let src = &p[start + "Valid example in this variant:\n".len()..];
            let src = src.split("\nTASK:").next().unwrap();
            compile(src).unwrap_or_else(|e| {
                panic!(
                    "{} prompt example is invalid: {}",
                    v.id,
                    basan_core::diag::render(&e)
                )
            });
        }
        let zh = xuan_initial(&task, &basan_core::lang::ZH);
        assert!(zh.contains("推=push"), "{zh}");
        assert!(zh.contains("长=len"), "{zh}");
        assert!(zh.contains("字=char_at"), "{zh}");
        assert!(zh.contains("转串=to_string"), "{zh}");
    }

    #[test]
    fn compact_prompt_is_short_and_valid() {
        let task = crate::tasks::Task {
            id: "probe".to_string(),
            title: "Probe".to_string(),
            kind: "implement".to_string(),
            suite: "core".to_string(),
            tags: Vec::new(),
            spec: "Print 1.".to_string(),
            expected_lines: vec!["1".to_string()],
            start_code: None,
            fixture: None,
            rust_start: None,
            rust_fixture: None,
            skeleton_zh: None,
            max_attempts: 2,
            timeout_ms: 1000,
            args: Vec::new(),
            stdin: None,
            modules: Vec::new(),
            files: Vec::new(),
            entry: "candidate.xn".to_string(),
        };
        for v in basan_core::lang::variants() {
            let p = xuan_initial_compact(&task, v);
            assert!(
                p.chars().count() < 1000,
                "{} compact prompt is {} chars",
                v.id,
                p.chars().count()
            );
        }
        let zh = xuan_initial_compact(&task, &basan_core::lang::ZH);
        assert!(zh.contains("设 t=0"), "{zh}");
        assert!(zh.contains("函 f"), "{zh}");
        assert!(zh.contains("[整]"), "{zh}");
        assert!(zh.contains("分"), "{zh}");
        assert!(zh.contains("p.x=2"), "{zh}");
        assert!(zh.contains("last expr returns"), "{zh}");
        assert!(!zh.contains("Range: 逐 i"), "range rule must not repeat: {zh}");
    }

    #[test]
    fn prompt_example_is_valid_in_every_variant() {
        for v in basan_core::lang::variants() {
            let src = example(v);
            compile(&src).unwrap_or_else(|e| {
                panic!(
                    "example for {} is invalid: {}\n{}",
                    v.id,
                    basan_core::diag::render(&e),
                    src
                )
            });
            assert!(keywords(v).contains(v.spell(Keyword::Fn)));
            assert!(src.contains(v.spell(Keyword::Struct)));
            assert!(src.contains(v.spell(Keyword::For)));
        }
    }
}
