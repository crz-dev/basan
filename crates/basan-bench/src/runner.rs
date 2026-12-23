use std::fs::{self, File};
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use crate::tasks::Task;

#[allow(dead_code)]
pub struct ExecResult {
    pub compiled: bool,
    pub rustc_ok: bool,
    pub ran: bool,
    pub passed: bool,
    pub failure: Option<String>,
    pub stdout: String,
}

/// Split a candidate into files. Accepts `=== file: name ===` markers, and
/// falls back to fenced blocks whose first line is `// name` or `# name`.
pub fn split_bundle(code: &str, allowed: &[String]) -> Vec<(String, String)> {
    let marked = split_markers(code);
    if !marked.is_empty() {
        return marked;
    }
    split_fences(code, allowed)
}

fn split_markers(code: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut name: Option<String> = None;
    let mut body = String::new();
    let mut preamble = String::new();
    for line in code.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("```") {
            continue;
        }
        if trimmed.starts_with("===") && trimmed.ends_with("===") && trimmed.len() > 6 {
            let inner = trimmed.trim_matches('=').trim();
            let inner = inner.strip_prefix("file:").unwrap_or(inner).trim();
            if !inner.is_empty() && !inner.contains(' ') && !inner.contains('\\') {
                if let Some(prev) = name.take() {
                    out.push((prev, body.trim_end().to_string() + "\n"));
                    body.clear();
                }
                name = Some(inner.to_string());
                continue;
            }
        }
        if name.is_some() {
            body.push_str(line);
            body.push('\n');
        } else {
            preamble.push_str(line);
            preamble.push('\n');
        }
    }
    if let Some(prev) = name {
        out.push((prev, body.trim_end().to_string() + "\n"));
    }
    if !preamble.trim().is_empty() {
        out.insert(0, (String::new(), preamble.trim_end().to_string() + "\n"));
    }
    out
}

fn split_fences(code: &str, allowed: &[String]) -> Vec<(String, String)> {
    let mut blocks: Vec<(String, String)> = Vec::new();
    let mut in_block = false;
    let mut body = String::new();
    let mut name: Option<String> = None;
    let mut first = false;
    for line in code.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("```") {
            if in_block {
                blocks.push((
                    name.take().unwrap_or_default(),
                    body.trim_end().to_string() + "\n",
                ));
                body.clear();
                in_block = false;
            } else {
                in_block = true;
                first = true;
                body.clear();
                name = None;
            }
            continue;
        }
        if !in_block {
            continue;
        }
        if first {
            first = false;
            let candidate = trimmed
                .strip_prefix("//")
                .or_else(|| trimmed.strip_prefix('#'))
                .map(str::trim);
            if let Some(candidate) = candidate {
                if allowed.iter().any(|name| name == candidate) {
                    name = Some(candidate.to_string());
                    continue;
                }
            }
        }
        body.push_str(line);
        body.push('\n');
    }
    let mut used: Vec<String> = blocks
        .iter()
        .filter_map(|(name, _)| if name.is_empty() { None } else { Some(name.clone()) })
        .collect();
    let mut next = 0;
    for (name, _) in blocks.iter_mut() {
        if name.is_empty() {
            while next < allowed.len() && used.contains(&allowed[next]) {
                next += 1;
            }
            if next < allowed.len() {
                *name = allowed[next].clone();
                used.push(allowed[next].clone());
            }
        }
    }
    blocks.retain(|(name, _)| !name.is_empty());
    blocks
}

fn rust_name(name: &str) -> String {
    name.strip_suffix(".xn")
        .map(|base| format!("{base}.rs"))
        .unwrap_or_else(|| name.to_string())
}

fn write_bundle(
    code: &str,
    dir: &Path,
    entry: &str,
    allowed: &[String],
) -> Result<std::path::PathBuf, String> {
    let mut files = split_bundle(code, allowed);
    if let Some(pos) = files.iter().position(|(name, _)| name.is_empty()) {
        let (_, body) = files.remove(pos);
        let code_like = ["函", "构", "fn ", "导入", "struct"]
            .iter()
            .any(|needle| body.contains(needle));
        if code_like {
            if let Some(target) = allowed
                .iter()
                .find(|name| name.as_str() != entry && !files.iter().any(|(n, _)| n == *name))
            {
                files.insert(0, (target.clone(), body));
            }
        }
    }
    if files.is_empty() {
        let path = dir.join(entry);
        fs::write(&path, code).map_err(|e| format!("cannot write {entry}: {e}"))?;
        return Ok(path);
    }
    for (name, body) in &files {
        if !allowed.iter().any(|a| a == name) {
            return Err(format!(
                "returned an unknown file `{name}`; allowed: {}",
                allowed.join(", ")
            ));
        }
        fs::write(dir.join(name), body)
            .map_err(|e| format!("cannot write {name}: {e}"))?;
    }
    if !files.iter().any(|(name, _)| name == entry) {
        return Err(format!(
            "missing entry file `{entry}`; returned: {}",
            files
                .iter()
                .map(|(name, _)| name.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    Ok(dir.join(entry))
}

/// Compile a Xuan candidate with the real Xuan pipeline, then rustc, then run it.
pub fn run_candidate(code: &str, task: &Task, dir: &Path) -> ExecResult {
    if let Err(e) = fs::create_dir_all(dir) {
        return fail(false, format!("cannot create work dir: {e}"));
    }
    for (name, text) in &task.modules {
        if let Err(e) = fs::write(dir.join(name), text) {
            return fail(false, format!("cannot stage module {name}: {e}"));
        }
    }
    let compiled = if !task.files.is_empty() {
        let path = match write_bundle(code, dir, &task.entry, &task.files) {
            Ok(path) => path,
            Err(e) => return fail(false, format!("multi-file candidate: {e}")),
        };
        basan_core::compile_file(&path)
    } else if task.modules.is_empty() {
        basan_core::compile_to_rust(code)
    } else {
        let entry = dir.join("candidate.xn");
        if let Err(e) = fs::write(&entry, code) {
            return fail(false, format!("cannot write entry file: {e}"));
        }
        basan_core::compile_file(&entry)
    };
    let out = match compiled {
        Ok(out) => out,
        Err(diags) => {
            return fail(
                false,
                format!("Xuan compile error:\n{}", basan_core::diag::render(&diags)),
            );
        }
    };
    fs::write(dir.join("program.ir"), &out.compiled.ir).ok();
    fs::write(dir.join("main.rs"), &out.rust).ok();
    execute_rust(task, dir, true, "main.rs")
}

/// Compile a plain-Rust baseline candidate and run it. Used for the `rust`
/// target so the benchmark can compare Xuan against the target language itself.
pub fn run_rust_candidate(code: &str, task: &Task, dir: &Path) -> ExecResult {
    if let Err(e) = fs::create_dir_all(dir) {
        return fail(false, format!("cannot create work dir: {e}"));
    }
    if task.files.is_empty() {
        if let Err(e) = fs::write(dir.join("main.rs"), code) {
            return fail(false, format!("cannot write Rust source: {e}"));
        }
        return execute_rust(task, dir, true, "main.rs");
    }
    let entry = rust_name(&task.entry);
    let allowed: Vec<String> = task.files.iter().map(|name| rust_name(name)).collect();
    let path = match write_bundle(code, dir, &entry, &allowed) {
        Ok(path) => path,
        Err(e) => return fail(false, format!("multi-file Rust candidate: {e}")),
    };
    let entry_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("main.rs")
        .to_string();
    execute_rust(task, dir, true, &entry_name)
}

fn execute_rust(task: &Task, dir: &Path, compiled: bool, entry: &str) -> ExecResult {
    let exe_name = if cfg!(windows) {
        "program.exe"
    } else {
        "program"
    };
    let exe = dir.join(exe_name);
    let rustc_out = dir.join("rustc.stdout.txt");
    let rustc_err = dir.join("rustc.stderr.txt");
    let mut rustc = Command::new("rustc");
    rustc
        .arg("--edition")
        .arg("2021")
        .arg("-O")
        .arg("-o")
        .arg(exe_name)
        .arg(entry)
        .current_dir(dir);
    let rustc_result = match run_proc(&mut rustc, 60_000, &rustc_out, &rustc_err, None) {
        Ok(r) => r,
        Err(e) => return fail(compiled, format!("cannot launch rustc: {e}")),
    };
    if !rustc_result.status_ok || rustc_result.timed_out {
        return ExecResult {
            compiled,
            rustc_ok: false,
            ran: false,
            passed: false,
            failure: Some(format!(
                "rustc failed{}:\n{}",
                if rustc_result.timed_out {
                    " (timed out)"
                } else {
                    ""
                },
                truncate(&rustc_result.stderr, 3000)
            )),
            stdout: String::new(),
        };
    }

    let run_out = dir.join("stdout.txt");
    let run_err = dir.join("stderr.txt");
    let mut run = Command::new(&exe);
    run.current_dir(dir);
    run.args(&task.args);
    let run_result = match run_proc(
        &mut run,
        task.timeout_ms,
        &run_out,
        &run_err,
        task.stdin.as_deref(),
    ) {
        Ok(r) => r,
        Err(e) => {
            return ExecResult {
                compiled,
                rustc_ok: true,
                ran: false,
                passed: false,
                failure: Some(format!("cannot launch program: {e}")),
                stdout: String::new(),
            }
        }
    };

    let actual = normalize(&run_result.stdout);
    let expected = normalize(&task.expected_stdout());
    if run_result.timed_out {
        return ExecResult {
            compiled,
            rustc_ok: true,
            ran: false,
            passed: false,
            failure: Some(format!(
                "program timed out after {} ms\npartial stdout:\n{}",
                task.timeout_ms,
                truncate(&actual, 1500)
            )),
            stdout: actual,
        };
    }
    if !run_result.status_ok {
        return ExecResult {
            compiled,
            rustc_ok: true,
            ran: true,
            passed: false,
            failure: Some(format!(
                "program exited with code {}\nstderr:\n{}\nstdout:\n{}",
                run_result.code.unwrap_or(-1),
                truncate(&run_result.stderr, 1500),
                truncate(&actual, 1500)
            )),
            stdout: actual,
        };
    }
    if actual != expected {
        return ExecResult {
            compiled,
            rustc_ok: true,
            ran: true,
            passed: false,
            failure: Some(format!(
                "output mismatch\nexpected:\n{}\nactual:\n{}",
                truncate(&expected, 2000),
                truncate(&actual, 2000)
            )),
            stdout: actual,
        };
    }

    ExecResult {
        compiled,
        rustc_ok: true,
        ran: true,
        passed: true,
        failure: None,
        stdout: actual,
    }
}

fn fail(compiled: bool, message: String) -> ExecResult {
    ExecResult {
        compiled,
        rustc_ok: false,
        ran: false,
        passed: false,
        failure: Some(message),
        stdout: String::new(),
    }
}

struct ProcResult {
    status_ok: bool,
    code: Option<i32>,
    timed_out: bool,
    stdout: String,
    stderr: String,
}

fn run_proc(
    cmd: &mut Command,
    timeout_ms: u64,
    out_path: &Path,
    err_path: &Path,
    stdin_text: Option<&str>,
) -> Result<ProcResult, String> {
    let stdout_file = File::create(out_path).map_err(|e| e.to_string())?;
    let stderr_file = File::create(err_path).map_err(|e| e.to_string())?;
    cmd.stdout(Stdio::from(stdout_file))
        .stderr(Stdio::from(stderr_file));
    if let Some(text) = stdin_text {
        let stdin_path = out_path.with_file_name("stdin.txt");
        fs::write(&stdin_path, text).map_err(|e| e.to_string())?;
        let stdin_file = File::open(&stdin_path).map_err(|e| e.to_string())?;
        cmd.stdin(Stdio::from(stdin_file));
    } else {
        cmd.stdin(Stdio::null());
    }

    let mut child = cmd.spawn().map_err(|e| e.to_string())?;
    let started = Instant::now();
    let mut timed_out = false;
    loop {
        match child.try_wait().map_err(|e| e.to_string())? {
            Some(_) => break,
            None => {
                if started.elapsed() >= Duration::from_millis(timeout_ms) {
                    timed_out = true;
                    let _ = child.kill();
                    let _ = child.wait();
                    break;
                }
                thread::sleep(Duration::from_millis(5));
            }
        }
    }

    let stdout = fs::read(out_path)
        .map(|b| String::from_utf8_lossy(&b).to_string())
        .unwrap_or_default();
    let stderr = fs::read(err_path)
        .map(|b| String::from_utf8_lossy(&b).to_string())
        .unwrap_or_default();
    let status = child.try_wait().map_err(|e| e.to_string())?;
    let code = status.and_then(|s| s.code());
    Ok(ProcResult {
        status_ok: !timed_out && code == Some(0),
        code,
        timed_out,
        stdout,
        stderr,
    })
}

fn normalize(s: &str) -> String {
    s.replace("\r\n", "\n")
}

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let head: String = s.chars().take(max).collect();
        format!("{head}…")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task() -> Task {
        Task {
            id: "rust-baseline".to_string(),
            title: "Rust baseline".to_string(),
            kind: "implement".to_string(),
            suite: "core".to_string(),
            tags: Vec::new(),
            spec: "Print hi".to_string(),
            expected_lines: vec!["hi".to_string()],
            start_code: None,
            fixture: None,
            rust_start: None,
            rust_fixture: None,
            skeleton_zh: None,
            max_attempts: 1,
            timeout_ms: 5000,
            args: Vec::new(),
            stdin: None,
            modules: Vec::new(),
            files: Vec::new(),
            entry: "candidate.xn".to_string(),
        }
    }

    #[test]
    fn split_bundle_reads_markers_and_skips_fences() {
        let bundle = "```xuan\n=== file: a.xn ===\nfn a() {}\n=== file: b.xn ===\nfn b() {}\n```";
        let files = split_bundle(bundle, &["a.xn".to_string(), "b.xn".to_string()]);
        assert_eq!(files.len(), 2);
        assert_eq!(files[0].0, "a.xn");
        assert_eq!(files[1].0, "b.xn");
        assert!(files[1].1.contains("fn b"));
    }

    #[test]
    fn split_bundle_keeps_code_before_the_first_marker() {
        let bundle = "函 helper() { 1 }\n=== file: main.xn ===\n函 main() { 印 helper() }\n";
        let files = split_bundle(
            bundle,
            &["helper.xn".to_string(), "main.xn".to_string()],
        );
        assert_eq!(files.len(), 2);
        assert_eq!(files[0].0, "");
        assert!(files[0].1.contains("helper"));
        assert_eq!(files[1].0, "main.xn");
    }

    #[test]
    fn rust_baseline_compiles_and_runs() {
        let dir = std::env::temp_dir().join(format!("xuan-rust-baseline-{}", std::process::id()));
        let result = run_rust_candidate("fn main() { println!(\"hi\"); }", &task(), &dir);
        assert!(result.passed, "{:?}", result.failure);
        let _ = fs::remove_dir_all(&dir);
    }
}
