mod dashboard;
mod json;
mod opencode;
mod prompt;
mod provider;
mod report;
mod runner;
mod target;
mod tasks;

use std::env;
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use basan_core::lang::{self, Variant};

use provider::{ApiConfig, Provider};
use report::Record;
use target::Target;
use tasks::Task;

const HELP: &str = "\
xuan-bench - benchmark language variants on coding tasks

Usage:
  xuan-bench [options]

Options:
  --tasks DIR            Task directory (default: tasks)
  --suite LIST           Comma list: core,feature,project,lsp,all (default: core)
  --tag LIST             Only tasks carrying any of these tags
  --only LIST            Only these task ids (overrides suite/tag filters)
  --list                 Print selected tasks and exit
  --variants LIST        Comma list: en,zh,hy (default: en,zh,hy)
  --runs N               Repetitions per task/variant (default: 1)
  --provider NAME        mock | api | agent (default: mock)
  --model NAME           API model id (default: $XUAN_BENCH_MODEL or deepseek-v4.1-flash)
  --base-url URL         OpenAI-compatible base (default: $XUAN_BASE_URL or https://api.deepseek.com)
  --price-in USD         Input price per 1M tokens (default: $XUAN_PRICE_INPUT)
  --price-out USD        Output price per 1M tokens (default: $XUAN_PRICE_OUTPUT)
  --max-attempts N       Override per-task repair budget
  --mock-fail-first      Mock only: force attempt 1 to fail (tests repair path)
  --baseline rust        Also run a plain-Rust baseline for every task
  --compact-prompt       Use the short Xuan prompt (default)
  --full-prompt          Use the long Xuan prompt
  --no-skeleton          Ignore task skeletons (measure from-scratch prompt)
  --no-think             Agent provider: disable DeepSeek thinking
  --agent-tools          Agent provider: let the model write files and run commands
  --max-steps N          Agent provider: abort a session after N steps (default: 80)
  --max-tool-repeats N   Agent provider: abort after N identical tool calls (default: 6)
  --max-tokens N         Agent provider: input+output budget per attempt (default: 20000000)
  --dashboard PATH       Write an interactive HTML dashboard after the run
  --from-jsonl PATH      Build a dashboard from existing results instead of running
  --out DIR              Results directory (default: bench/results)
  --work DIR             Generated-code directory (default: system temp)
  -h, --help

Quick start:
  cargo bench-xuan --list
  cargo bench-xuan --provider mock --baseline rust
  cargo bench-xuan --suite core,feature --provider agent --runs 3

API keys are read only from the environment: XUAN_API_KEY or DEEPSEEK_API_KEY.
The mock provider renders checked-in fixtures; it validates the harness and is
not a model benchmark.

The agent provider shells out to `opencode run` with all tools disabled, so it
uses the local OpenCode login instead of an API key. If --model has no provider
prefix, `opencode-go/` is assumed.
";

struct Options {
    tasks: PathBuf,
    suites: Vec<String>,
    tags: Vec<String>,
    only: Vec<String>,
    list: bool,
    variants: Vec<String>,
    runs: u32,
    provider: String,
    model: String,
    base_url: String,
    price_in: Option<f64>,
    price_out: Option<f64>,
    max_attempts: Option<u32>,
    mock_fail_first: bool,
    baseline_rust: bool,
    compact_prompt: bool,
    no_skeleton: bool,
    no_think: bool,
    agent_tools: bool,
    max_steps: u32,
    max_tool_repeats: u32,
    max_tokens: u64,
    dashboard: Option<PathBuf>,
    from_jsonl: Option<PathBuf>,
    out: PathBuf,
    work: PathBuf,
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("xuan-bench: {e}");
            ExitCode::from(2)
        }
    }
}

fn run() -> Result<(), String> {
    let opts = parse_args()?;

    if let Some(from) = &opts.from_jsonl {
        let records = report::load_jsonl(from)?;
        let path = opts
            .dashboard
            .as_ref()
            .ok_or("--from-jsonl needs --dashboard PATH")?;
        let provider = records
            .first()
            .map(|r| r.provider.clone())
            .unwrap_or_else(|| "unknown".to_string());
        let model = records
            .first()
            .map(|r| r.model.clone())
            .unwrap_or_else(|| "unknown".to_string());
        write_dashboard(path, &records, &provider, &model)?;
        println!("dashboard: {}", path.display());
        return Ok(());
    }

    let tasks = select_tasks(tasks::load_all(&opts.tasks)?, &opts)?;
    if opts.list {
        println!("{:<28} {:<9} {:<10} {}", "id", "suite", "kind", "tags");
        for task in &tasks {
            let tags = if task.tags.is_empty() {
                "-".to_string()
            } else {
                task.tags.join(",")
            };
            println!(
                "{:<28} {:<9} {:<10} {}",
                task.id, task.suite, task.kind, tags
            );
        }
        println!("\n{} task(s)", tasks.len());
        return Ok(());
    }

    let mut variants: Vec<&'static Variant> = Vec::new();
    for id in &opts.variants {
        let v = lang::variant(id).ok_or_else(|| format!("unknown variant `{id}`"))?;
        if !variants.iter().any(|x| x.id == v.id) {
            variants.push(v);
        }
    }

    let provider = build_provider(&opts)?;
    let mut targets: Vec<Target> = variants.iter().map(|v| Target::Xuan(v)).collect();
    if opts.baseline_rust {
        targets.push(Target::Rust);
    }

    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| format!("{}-{}", d.as_secs(), d.subsec_millis()))
        .unwrap_or_else(|_| "run".to_string());
    let out_dir = opts.out.join(format!("session-{stamp}"));
    let work_dir = opts.work.join(format!("session-{stamp}"));
    fs::create_dir_all(&out_dir)
        .map_err(|e| format!("cannot create {}: {e}", out_dir.display()))?;
    fs::create_dir_all(&work_dir)
        .map_err(|e| format!("cannot create {}: {e}", work_dir.display()))?;

    let jsonl_path = out_dir.join("results.jsonl");
    let md_path = out_dir.join("summary.md");
    let mut jsonl = BufWriter::new(
        File::create(&jsonl_path)
            .map_err(|e| format!("cannot create {}: {e}", jsonl_path.display()))?,
    );

    let total = tasks.len() * targets.len() * opts.runs as usize;
    let mut done = 0usize;
    let mut records = Vec::new();

    for task in &tasks {
        for target in &targets {
            for run in 1..=opts.runs {
                let record = run_once(&opts, &provider, task, *target, run, &work_dir);
                done += 1;
                let status = if record.success { "PASS" } else { "FAIL" };
                println!(
                    "[{done}/{total}] {:<12} {:<4} run {}: {} attempts={} tools={} tokens={} time={}ms",
                    record.task,
                    record.variant,
                    record.run,
                    status,
                    record.attempts,
                    record.tool_calls,
                    record.input_tokens + record.output_tokens,
                    record.elapsed_ms
                );
                if !record.success {
                    if let Some(err) = &record.error {
                        let first = err.lines().next().unwrap_or("");
                        println!("    {}", truncate(first, 160));
                    }
                }
                writeln!(jsonl, "{}", record.json_line())
                    .map_err(|e| format!("cannot write results: {e}"))?;
                records.push(record);
            }
        }
    }
    jsonl
        .flush()
        .map_err(|e| format!("cannot flush results: {e}"))?;

    let summary = report::markdown(&records, provider.label(), provider.model());
    fs::write(&md_path, &summary)
        .map_err(|e| format!("cannot write {}: {e}", md_path.display()))?;

    if let Some(path) = &opts.dashboard {
        write_dashboard(path, &records, provider.label(), provider.model())?;
    }

    println!("\n{summary}");
    println!("results: {}", jsonl_path.display());
    println!("summary: {}", md_path.display());
    if let Some(path) = &opts.dashboard {
        println!("dashboard: {}", path.display());
    }
    Ok(())
}

fn write_dashboard(
    path: &Path,
    records: &[Record],
    provider: &str,
    model: &str,
) -> Result<(), String> {
    let html = dashboard::render(records, provider, model);
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
        }
    }
    fs::write(path, html).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

fn build_provider(opts: &Options) -> Result<Provider, String> {
    match opts.provider.as_str() {
        "mock" => Ok(Provider::Mock {
            fail_first: opts.mock_fail_first,
        }),
        "api" => {
            let api_key = env::var("XUAN_API_KEY")
                .or_else(|_| env::var("DEEPSEEK_API_KEY"))
                .map_err(|_| {
                    "api provider needs XUAN_API_KEY or DEEPSEEK_API_KEY in the environment"
                        .to_string()
                })?;
            if api_key.trim().is_empty() {
                return Err("API key is empty".to_string());
            }
            Ok(Provider::Api(ApiConfig {
                base_url: opts.base_url.clone(),
                api_key,
                model: opts.model.clone(),
                price_in: opts.price_in,
                price_out: opts.price_out,
            }))
        }
        "agent" | "opencode" => {
            let mut model = if opts.model.contains('/') {
                opts.model.clone()
            } else {
                format!("opencode-go/{}", opts.model)
            };
            if opts.no_think && !model.contains('#') {
                model.push_str("#no-think");
            }
            Ok(Provider::Agent(opencode::AgentConfig {
                model,
                price_in: opts.price_in,
                price_out: opts.price_out,
                timeout_ms: 300_000,
                tools: opts.agent_tools,
                max_steps: opts.max_steps,
                max_repeat_tool_calls: opts.max_tool_repeats,
                max_tokens: opts.max_tokens,
            }))
        }
        other => Err(format!(
            "unknown provider `{other}` (expected mock, api, or agent)"
        )),
    }
}

fn run_once(
    opts: &Options,
    provider: &Provider,
    task: &Task,
    target: Target,
    run: u32,
    work_root: &Path,
) -> Record {
    let started = Instant::now();
    let max_attempts = opts.max_attempts.unwrap_or(task.max_attempts).max(1);

    let mut input_tokens = 0u64;
    let mut output_tokens = 0u64;
    let mut generation_ms = 0u128;
    let mut tool_calls = 0u32;
    let mut attempts = 0u32;
    let mut last_failure: Option<String> = None;
    let mut transport_error: Option<String> = None;
    let mut exec = None;

    let mut prompt = if opts.agent_tools {
        prompt::tools(task, target, &xuan_cli())
    } else {
        prompt::initial(task, target, opts.compact_prompt, opts.no_skeleton)
    };
    for attempt in 1..=max_attempts {
        attempts = attempt;
        let dir = work_root
            .join(format!("{}-{}-run{}", task.id, target.id(), run))
            .join(format!("attempt-{attempt}"));
        let tag = format!("{}-{}-run{}-attempt{}", task.id, target.id(), run, attempt);

        let generation = match provider.generate(&prompt, task, target, &dir, &tag) {
            Ok(g) => g,
            Err(e) => {
                transport_error = Some(e);
                break;
            }
        };
        input_tokens += generation.input_tokens;
        output_tokens += generation.output_tokens;
        generation_ms += generation.generation_ms;
        tool_calls += generation.tool_calls;

        if let Err(e) = fs::create_dir_all(&dir) {
            transport_error = Some(format!("cannot create {}: {e}", dir.display()));
            break;
        }
        let candidate_name = if target.is_rust() {
            "candidate.rs"
        } else {
            "candidate.xn"
        };
        if let Err(e) = fs::write(dir.join(candidate_name), &generation.code) {
            transport_error = Some(format!("cannot write candidate: {e}"));
            break;
        }

        let result = if target.is_rust() {
            runner::run_rust_candidate(&generation.code, task, &dir)
        } else {
            runner::run_candidate(&generation.code, task, &dir)
        };
        let passed = result.passed;
        let failure = result.failure.clone();
        exec = Some(result);
        if passed {
            break;
        }
        last_failure = failure;
        if attempt < max_attempts {
            prompt = if opts.agent_tools {
                prompt::tools_repair(
                    task,
                    target,
                    last_failure.as_deref().unwrap_or("unknown failure"),
                    &xuan_cli(),
                )
            } else {
                prompt::repair(
                    task,
                    target,
                    &generation.code,
                    &repair_failure(last_failure.as_deref().unwrap_or("unknown failure")),
                    opts.compact_prompt,
                )
            };
        }
    }

    let (success, compile_ok, rustc_ok, tests_ok) = match &exec {
        Some(r) => (r.passed, r.compiled && r.rustc_ok, r.rustc_ok, r.passed),
        None => (false, false, false, false),
    };
    let error = if success {
        None
    } else {
        transport_error
            .or(last_failure)
            .or_else(|| Some("no attempt completed".to_string()))
    };

    Record {
        task: task.id.clone(),
        kind: task.kind.clone(),
        variant: target.id().to_string(),
        run,
        provider: provider.label().to_string(),
        model: provider.model().to_string(),
        success,
        compile_ok,
        rustc_ok,
        tests_ok,
        attempts,
        input_tokens,
        output_tokens,
        cost_usd: provider.cost(input_tokens, output_tokens),
        elapsed_ms: started.elapsed().as_millis(),
        generation_ms,
        tool_calls,
        error,
    }
}

fn parse_args() -> Result<Options, String> {
    let mut opts = Options {
        tasks: PathBuf::from("tasks"),
        suites: vec!["core".into()],
        tags: Vec::new(),
        only: Vec::new(),
        list: false,
        variants: vec!["en".into(), "zh".into(), "hy".into()],
        runs: 1,
        provider: "mock".into(),
        model: env::var("XUAN_BENCH_MODEL").unwrap_or_else(|_| "deepseek-v4.1-flash".into()),
        base_url: env::var("XUAN_BASE_URL").unwrap_or_else(|_| "https://api.deepseek.com".into()),
        price_in: env_price("XUAN_PRICE_INPUT")?,
        price_out: env_price("XUAN_PRICE_OUTPUT")?,
        max_attempts: None,
        mock_fail_first: env::var("XUAN_MOCK_FAIL_FIRST")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false),
        baseline_rust: false,
        compact_prompt: true,
        no_skeleton: false,
        no_think: false,
        agent_tools: false,
        max_steps: 80,
        max_tool_repeats: 6,
        max_tokens: 20_000_000,
        dashboard: None,
        from_jsonl: None,
        out: PathBuf::from("bench/results"),
        // Keep OpenCode's working directory outside the repository: otherwise
        // it loads the project's AGENTS.md into every benchmark session and
        // inflates the input-token measurement for both languages.
        work: env::temp_dir().join("xuan-bench-work"),
    };

    let args: Vec<String> = env::args().skip(1).collect();
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        let mut value = || -> Result<String, String> {
            i += 1;
            args.get(i)
                .cloned()
                .ok_or_else(|| format!("`{arg}` needs a value"))
        };
        match arg {
            "-h" | "--help" => {
                print!("{HELP}");
                std::process::exit(0);
            }
            "--tasks" => opts.tasks = PathBuf::from(value()?),
            "--suite" => opts.suites = split_list(&value()?),
            "--tag" => opts.tags = split_list(&value()?),
            "--only" => opts.only = split_list(&value()?),
            "--list" => opts.list = true,
            "--variants" => {
                opts.variants = value()?
                    .split(',')
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect();
            }
            "--runs" => opts.runs = parse_u32("--runs", &value()?)?,
            "--provider" => opts.provider = value()?,
            "--model" => opts.model = value()?,
            "--base-url" => opts.base_url = value()?,
            "--price-in" => opts.price_in = Some(parse_price("--price-in", &value()?)?),
            "--price-out" => opts.price_out = Some(parse_price("--price-out", &value()?)?),
            "--max-attempts" => opts.max_attempts = Some(parse_u32("--max-attempts", &value()?)?),
            "--mock-fail-first" => opts.mock_fail_first = true,
            "--compact-prompt" => opts.compact_prompt = true,
            "--full-prompt" => opts.compact_prompt = false,
            "--no-skeleton" => opts.no_skeleton = true,
            "--no-think" => opts.no_think = true,
            "--agent-tools" => opts.agent_tools = true,
            "--max-steps" => opts.max_steps = parse_u32("--max-steps", &value()?)?,
            "--max-tool-repeats" => {
                opts.max_tool_repeats = parse_u32("--max-tool-repeats", &value()?)?
            }
            "--max-tokens" => opts.max_tokens = parse_u64("--max-tokens", &value()?)?,
            "--baseline" => {
                let v = value()?;
                if v != "rust" {
                    return Err(format!("unknown baseline `{v}` (only `rust` is supported)"));
                }
                opts.baseline_rust = true;
            }
            "--dashboard" => opts.dashboard = Some(PathBuf::from(value()?)),
            "--from-jsonl" => opts.from_jsonl = Some(PathBuf::from(value()?)),
            "--out" => opts.out = PathBuf::from(value()?),
            "--work" => opts.work = PathBuf::from(value()?),
            other => return Err(format!("unknown argument `{other}` (try --help)")),
        }
        i += 1;
    }
    if opts.runs == 0 {
        return Err("--runs must be at least 1".to_string());
    }
    Ok(opts)
}

fn select_tasks(tasks: Vec<Task>, opts: &Options) -> Result<Vec<Task>, String> {
    let selected: Vec<Task> = tasks
        .into_iter()
        .filter(|task| {
            if !opts.only.is_empty() {
                return opts.only.iter().any(|id| id == &task.id);
            }
            let suite_ok = opts.suites.is_empty()
                || opts
                    .suites
                    .iter()
                    .any(|suite| suite == "all" || suite == &task.suite);
            let tag_ok = opts.tags.is_empty()
                || opts.tags.iter().any(|tag| task.tags.contains(tag));
            suite_ok && tag_ok
        })
        .collect();
    if selected.is_empty() {
        let wanted = if !opts.only.is_empty() {
            format!("ids: {}", opts.only.join(", "))
        } else {
            let mut parts = Vec::new();
            if !opts.suites.is_empty() {
                parts.push(format!("suites: {}", opts.suites.join(", ")));
            }
            if !opts.tags.is_empty() {
                parts.push(format!("tags: {}", opts.tags.join(", ")));
            }
            parts.join("; ")
        };
        return Err(format!("no tasks matched ({wanted})"));
    }
    Ok(selected)
}

fn split_list(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(|item| item.trim().to_string())
        .filter(|item| !item.is_empty())
        .collect()
}

fn parse_u32(flag: &str, value: &str) -> Result<u32, String> {
    value
        .parse::<u32>()
        .map_err(|_| format!("{flag} needs a non-negative integer, got `{value}`"))
}

fn parse_u64(flag: &str, value: &str) -> Result<u64, String> {
    value
        .parse::<u64>()
        .map_err(|_| format!("{flag} needs a non-negative integer, got `{value}`"))
}

fn parse_price(flag: &str, value: &str) -> Result<f64, String> {
    let p = value
        .parse::<f64>()
        .map_err(|_| format!("{flag} needs a number, got `{value}`"))?;
    if p < 0.0 {
        return Err(format!("{flag} cannot be negative"));
    }
    Ok(p)
}

fn env_price(name: &str) -> Result<Option<f64>, String> {
    match env::var(name) {
        Ok(v) if !v.trim().is_empty() => parse_price(name, v.trim()).map(Some),
        _ => Ok(None),
    }
}

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let head: String = s.chars().take(max).collect();
        format!("{head}…")
    }
}

/// Keep only the first error(s) from a failure: a full rustc dump is the most
/// expensive part of a repair prompt and the later lines are rarely actionable.
fn repair_failure(text: &str) -> String {
    let head = text.lines().take(14).collect::<Vec<_>>().join("\n");
    truncate(&head, 1100)
}

/// Path to the xuan CLI for tool-enabled agent sessions. Prefer `XUAN_CLI`,
/// then the binary next to `xuan-bench`, then PATH.
fn xuan_cli() -> String {
    if let Ok(path) = env::var("XUAN_CLI") {
        if !path.trim().is_empty() {
            return path;
        }
    }
    if let Ok(exe) = env::current_exe() {
        if let Some(dir) = exe.parent() {
            let name = if cfg!(windows) { "xuan.exe" } else { "xuan" };
            let candidate = dir.join(name);
            if candidate.is_file() {
                return candidate.display().to_string();
            }
        }
    }
    "xuan".to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repair_failure_keeps_only_the_head() {
        let text = (0..40).map(|i| format!("line {i}")).collect::<Vec<_>>().join("\n");
        let kept = repair_failure(&text);
        assert!(kept.lines().count() <= 14);
        assert!(kept.starts_with("line 0"));
    }

    fn task(id: &str, suite: &str, tags: &[&str]) -> Task {        Task {
            id: id.to_string(),
            title: id.to_string(),
            kind: "implement".to_string(),
            suite: suite.to_string(),
            tags: tags.iter().map(|tag| tag.to_string()).collect(),
            spec: "test".to_string(),
            expected_lines: vec!["ok".to_string()],
            start_code: None,
            fixture: None,
            rust_start: None,
            rust_fixture: None,
            skeleton_zh: None,
            max_attempts: 1,
            timeout_ms: 1000,
            args: Vec::new(),
            stdin: None,
            modules: Vec::new(),
            files: Vec::new(),
            entry: "candidate.xn".to_string(),
        }
    }

    fn options(suites: &[&str], tags: &[&str], only: &[&str]) -> Options {
        Options {
            tasks: PathBuf::from("tasks"),
            suites: suites.iter().map(|value| value.to_string()).collect(),
            tags: tags.iter().map(|value| value.to_string()).collect(),
            only: only.iter().map(|value| value.to_string()).collect(),
            list: false,
            variants: vec!["en".to_string()],
            runs: 1,
            provider: "mock".to_string(),
            model: String::new(),
            base_url: String::new(),
            price_in: None,
            price_out: None,
            max_attempts: None,
            mock_fail_first: false,
            baseline_rust: false,
            compact_prompt: true,
            no_skeleton: false,
            no_think: false,
            agent_tools: false,
            max_steps: 80,
            max_tool_repeats: 6,
            max_tokens: 20_000_000,
            dashboard: None,
            from_jsonl: None,
            out: PathBuf::from("bench/results"),
            work: PathBuf::from("bench/work"),
        }
    }

    #[test]
    fn suites_tags_and_ids_filter_tasks() {
        let tasks = vec![
            task("core", "core", &[]),
            task("json", "feature", &["json"]),
            task("io", "feature", &["io"]),
        ];
        let core = select_tasks(tasks.clone(), &options(&["core"], &[], &[])).unwrap();
        assert_eq!(core.len(), 1);
        assert_eq!(core[0].id, "core");

        let features = select_tasks(tasks.clone(), &options(&["feature"], &[], &[])).unwrap();
        assert_eq!(features.len(), 2);

        let tagged = select_tasks(tasks.clone(), &options(&["all"], &["json"], &[])).unwrap();
        assert_eq!(tagged.len(), 1);
        assert_eq!(tagged[0].id, "json");

        let only = select_tasks(tasks, &options(&["core"], &[], &["io"])).unwrap();
        assert_eq!(only.len(), 1);
        assert_eq!(only[0].id, "io");
    }

    #[test]
    fn empty_selection_is_an_error() {
        let tasks = vec![task("core", "core", &[])];
        let error = select_tasks(tasks, &options(&["feature"], &[], &[])).unwrap_err();
        assert!(error.contains("no tasks matched"), "{error}");
    }

    #[test]
    fn comma_lists_ignore_empty_items() {
        assert_eq!(
            split_list(" core, feature , "),
            vec!["core".to_string(), "feature".to_string()]
        );
    }
}
