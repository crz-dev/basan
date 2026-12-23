//! OpenCode agent provider.
//!
//! This shells out to the local `opencode run` CLI with tools disabled. It uses
//! the machine's existing OpenCode login instead of an API key, which makes the
//! benchmark repeatable in environments where only the agent session has model
//! access. The prompt is attached as a file, so large prompts do not hit
//! command-line length limits.
//!
//! Event JSON is emitted by `opencode run --format json`. Token counts are
//! summed across steps: input includes cache reads/writes, output includes
//! reasoning. These are session token counts, not necessarily the provider's
//! billing units.

use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::env;
use std::fs::{self, File};
use std::hash::{Hash, Hasher};
use std::io::{BufRead, BufReader, BufWriter, Write};
use std::path::Path;
#[cfg(windows)]
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use crate::json::{escape, Json};
use crate::provider::{extract_code, truncate, Generation};

const AGENT: &str = "xuan-bench";
const MESSAGE: &str = "Read the attached file and return the complete program source only.";

pub struct AgentConfig {
    pub model: String,
    pub price_in: Option<f64>,
    pub price_out: Option<f64>,
    pub timeout_ms: u64,
    /// Let the agent write files and run commands instead of returning code.
    pub tools: bool,
    /// Abort the session after this many model steps (0 disables the cap).
    pub max_steps: u32,
    /// Abort when one tool call repeats with identical input (0 disables it).
    pub max_repeat_tool_calls: u32,
    /// Per-attempt input+output token budget (0 disables it).
    pub max_tokens: u64,
}

/// Watches the event stream while the session runs and trips a hard stop when
/// the model stops making progress. OpenCode runs the agent loop in its server
/// process, so the caller must kill the process (started with `--standalone`)
/// for these limits to actually stop the work.
struct Guard {
    max_steps: u32,
    max_repeat_tool_calls: u32,
    max_tokens: u64,
    steps: u32,
    tokens: u64,
    repeats: HashMap<u64, u32>,
    trip: Option<String>,
}

impl Guard {
    fn new(cfg: &AgentConfig) -> Guard {
        Guard {
            max_steps: cfg.max_steps,
            max_repeat_tool_calls: cfg.max_repeat_tool_calls,
            max_tokens: cfg.max_tokens,
            steps: 0,
            tokens: 0,
            repeats: HashMap::new(),
            trip: None,
        }
    }

    fn observe(&mut self, line: &str) {
        if self.trip.is_some() {
            return;
        }
        let Ok(event) = Json::parse(line.trim()) else {
            return;
        };
        match event.get("type").and_then(Json::as_str).unwrap_or("") {
            "step_finish" => {
                self.steps += 1;
                if let Some(tokens) = event.get("part").and_then(|p| p.get("tokens")) {
                    let (input, output) = usage(tokens);
                    self.tokens += input + output;
                }
                if self.max_steps > 0 && self.steps >= self.max_steps {
                    self.trip = Some(format!(
                        "step limit reached ({} steps, --max-steps {})",
                        self.steps, self.max_steps
                    ));
                } else if self.max_tokens > 0 && self.tokens >= self.max_tokens {
                    self.trip = Some(format!(
                        "token budget exhausted ({} tokens, --max-tokens {})",
                        self.tokens, self.max_tokens
                    ));
                }
            }
            "tool_use" | "tool" => {
                if self.max_repeat_tool_calls == 0 {
                    return;
                }
                let part = event.get("part");
                let name = part
                    .and_then(|p| p.get("tool"))
                    .and_then(Json::as_str)
                    .unwrap_or("tool");
                let input = part
                    .and_then(|p| p.get("state"))
                    .and_then(|s| s.get("input"));
                let mut hasher = DefaultHasher::new();
                name.hash(&mut hasher);
                if let Some(input) = input {
                    format!("{input:?}").hash(&mut hasher);
                }
                let sig = hasher.finish();
                let count = {
                    let count = self.repeats.entry(sig).or_insert(0);
                    *count += 1;
                    *count
                };
                if count >= self.max_repeat_tool_calls {
                    self.trip = Some(format!(
                        "tool `{name}` repeated {count} times with identical input (--max-tool-repeats {})",
                        self.max_repeat_tool_calls
                    ));
                }
            }
            _ => {}
        }
    }
}

pub fn generate(
    cfg: &AgentConfig,
    prompt: &str,
    task: &crate::tasks::Task,
    target: crate::target::Target,
    work: &Path,
    tag: &str,
) -> Result<Generation, String> {
    fs::create_dir_all(work).map_err(|e| format!("cannot create work dir: {e}"))?;
    if cfg.tools {
        for (name, text) in &task.modules {
            fs::write(work.join(name), text)
                .map_err(|e| format!("cannot stage module {name}: {e}"))?;
        }
    }
    write_config(work, &cfg.model, cfg.tools)?;

    let prompt_path = work.join(format!("{tag}-prompt.txt"));
    fs::write(&prompt_path, prompt).map_err(|e| format!("cannot write prompt: {e}"))?;
    // opencode resolves --file relative to its own working directory, so hand
    // it an absolute path even when the benchmark was invoked with a relative
    // --work directory.
    let prompt_abs = if prompt_path.is_absolute() {
        prompt_path.clone()
    } else {
        env::current_dir()
            .map_err(|e| format!("cannot resolve current dir: {e}"))?
            .join(&prompt_path)
    };
    let events_path = work.join(format!("{tag}-opencode.jsonl"));
    let stderr_path = work.join(format!("{tag}-opencode.stderr.txt"));
    let events_file =
        File::create(&events_path).map_err(|e| format!("cannot create events file: {e}"))?;
    let stderr_file =
        File::create(&stderr_path).map_err(|e| format!("cannot create stderr file: {e}"))?;

    let started = Instant::now();
    let mut command = base_command();
    command
        .arg("run")
        .arg("--standalone")
        .arg("--agent")
        .arg(AGENT)
        .arg("--format")
        .arg("json")
        .arg("--archived")
        .arg("--model")
        .arg(&cfg.model)
        .arg("--file")
        .arg(&prompt_abs);
    if cfg.tools {
        command.arg("--auto");
    }
    let mut child = command
        .arg(if cfg.tools {
            "Build the app in the current directory. Follow the attached file."
        } else {
            MESSAGE
        })
        .current_dir(work)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::from(stderr_file))
        .spawn()
        .map_err(|e| format!("cannot launch opencode (is the CLI on PATH?): {e}"))?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "cannot capture opencode output".to_string())?;

    // Drain stdout on a worker so the child never blocks, keep the artifact,
    // and inspect events as they arrive to enforce the run limits.
    let guard = Arc::new(Mutex::new(Guard::new(cfg)));
    let watch = Arc::clone(&guard);
    let reader = thread::spawn(move || {
        let mut sink = BufWriter::new(events_file);
        for line in BufReader::new(stdout).lines() {
            let Ok(line) = line else { break };
            if let Ok(mut guard) = watch.lock() {
                guard.observe(&line);
            }
            if writeln!(sink, "{line}").is_err() || sink.flush().is_err() {
                break;
            }
        }
    });

    let timeout = Duration::from_millis(cfg.timeout_ms.max(1_000));
    let mut timed_out = false;
    let mut tripped: Option<String> = None;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => {
                if let Ok(guard) = guard.lock() {
                    tripped = guard.trip.clone();
                }
                if tripped.is_some() {
                    let _ = child.kill();
                    let _ = child.wait();
                    break;
                }
                if started.elapsed() >= timeout {
                    timed_out = true;
                    let _ = child.kill();
                    let _ = child.wait();
                    break;
                }
                thread::sleep(Duration::from_millis(50));
            }
            Err(e) => return Err(format!("cannot wait for opencode: {e}")),
        }
    }
    let _ = reader.join();
    let elapsed = started.elapsed().as_millis();

    let events = fs::read_to_string(&events_path).unwrap_or_default();
    let stderr = fs::read_to_string(&stderr_path).unwrap_or_default();
    if tripped.is_none() {
        if let Ok(guard) = guard.lock() {
            tripped = guard.trip.clone();
        }
    }
    if let Some(reason) = tripped {
        return Err(format!(
            "opencode stopped by a benchmark limit: {reason}\nstderr:\n{}",
            truncate(&stderr, 1000)
        ));
    }
    if timed_out {
        return Err(format!(
            "opencode timed out after {} ms\nstderr:\n{}",
            cfg.timeout_ms,
            truncate(&stderr, 1000)
        ));
    }
    if events.trim().is_empty() {
        return Err(format!(
            "opencode returned no events\nstderr:\n{}",
            truncate(&stderr, 1500)
        ));
    }

    let (text, input_tokens, output_tokens, tool_calls) = parse_events(&events)?;
    let code = if cfg.tools {
        collect_files(task, target, work).unwrap_or_else(|| extract_code(&text))
    } else {
        extract_code(&text)
    };
    Ok(Generation {
        code,
        input_tokens,
        output_tokens,
        generation_ms: elapsed,
        tool_calls,
    })
}

/// Read the files the tool-enabled agent wrote and turn them into a marker
/// bundle the normal runner already understands.
fn collect_files(
    task: &crate::tasks::Task,
    target: crate::target::Target,
    work: &Path,
) -> Option<String> {
    let names: Vec<String> = if target.is_rust() {
        task.files
            .iter()
            .map(|name| {
                name.strip_suffix(".xn")
                    .map(|base| format!("{base}.rs"))
                    .unwrap_or_else(|| name.clone())
            })
            .collect()
    } else {
        task.files.clone()
    };
    let names = if names.is_empty() {
        vec![if target.is_rust() {
            "main.rs".to_string()
        } else {
            "main.xn".to_string()
        }]
    } else {
        names
    };
    let mut bundle = String::new();
    let mut found = false;
    for name in names {
        if let Ok(text) = fs::read_to_string(work.join(&name)) {
            bundle.push_str(&format!("=== file: {name} ===\n{}\n", text.trim_end()));
            found = true;
        }
    }
    if found {
        Some(bundle)
    } else {
        None
    }
}

/// Locate the OpenCode CLI. On Windows the npm install is a `.cmd` shim, which
/// cannot be spawned directly, so prefer the real executable behind it.
fn base_command() -> Command {
    if let Some(bin) = env::var_os("XUAN_OPENCODE_BIN") {
        return Command::new(bin);
    }
    #[cfg(windows)]
    {
        if let Some(exe) = find_windows_exe() {
            return Command::new(exe);
        }
        let mut cmd = Command::new("cmd");
        cmd.arg("/C").arg("opencode");
        return cmd;
    }
    #[cfg(not(windows))]
    {
        Command::new("opencode")
    }
}

#[cfg(windows)]
fn find_windows_exe() -> Option<PathBuf> {
    const CANDIDATES: [&str; 3] = [
        "opencode.exe",
        "node_modules/@opencode/cli/bin/opencode.exe",
        "node_modules/@opencode-ai/cli/bin/opencode.exe",
    ];
    if let Some(path) = env::var_os("PATH") {
        for dir in env::split_paths(&path) {
            for rel in CANDIDATES {
                let candidate = dir.join(rel);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }
    if let Some(appdata) = env::var_os("APPDATA") {
        for rel in &CANDIDATES[1..] {
            let candidate = PathBuf::from(&appdata).join("npm").join(rel);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

fn write_config(work: &Path, model: &str, tools: bool) -> Result<(), String> {
    let dir = work.join(".opencode");
    fs::create_dir_all(&dir).map_err(|e| format!("cannot create .opencode dir: {e}"))?;
    let (provider, base_model) = match model.split_once('/') {
        Some((provider, rest)) => (provider, rest.split('#').next().unwrap_or(rest)),
        None => ("opencode-go", model.split('#').next().unwrap_or(model)),
    };
    let tools_json = if tools {
        "{ \"*\": false, \"read\": true, \"write\": true, \"edit\": true, \"bash\": true, \"shell\": true }"
    } else {
        "{ \"*\": false }"
    };
    let system = if tools {
        "      \"prompt\": \"Work only in the current directory. Never explore or read files outside it. Write the requested files, run the tests, fix at most once, then stop with one line.\",\n"
    } else {
        ""
    };
    let config = format!(
        concat!(
            "{{\n",
            "  \"$schema\": \"https://opencode.ai/config.json\",\n",
            "  \"agent\": {{\n",
            "    \"{}\": {{\n",
            "      \"description\": \"Xuan benchmark code generator (tools disabled)\",\n",
            "{}",
            "      \"mode\": \"primary\",\n",
            "      \"model\": \"{}\",\n",
            "      \"tools\": {}\n",
            "    }}\n",
            "  }},\n",
            "  \"providers\": {{\n",
            "    \"{}\": {{\n",
            "      \"models\": {{\n",
            "        \"{}\": {{\n",
            "          \"variants\": [\n",
            "            {{ \"id\": \"no-think\", \"body\": {{ \"thinking\": {{ \"type\": \"disabled\" }}, \"temperature\": 0 }} }}\n",
            "          ]\n",
            "        }}\n",
            "      }}\n",
            "    }}\n",
            "  }}\n",
            "}}\n"
        ),
        AGENT,
        system,
        escape(model),
        tools_json,
        escape(provider),
        escape(base_model)
    );
    fs::write(dir.join("opencode.json"), config)
        .map_err(|e| format!("cannot write opencode config: {e}"))
}

/// Input includes cache reads/writes, output includes reasoning, matching the
/// session token accounting used by the benchmark report.
fn usage(tokens: &Json) -> (u64, u64) {
    let get = |key: &str| tokens.get(key).and_then(Json::as_u64).unwrap_or(0);
    let cache = |key: &str| {
        tokens
            .get("cache")
            .and_then(|c| c.get(key))
            .and_then(Json::as_u64)
            .unwrap_or(0)
    };
    (
        get("input") + cache("read") + cache("write"),
        get("output") + get("reasoning"),
    )
}

/// Parse the JSONL event stream printed by `opencode run --format json`.
/// Returns (assistant text, input tokens, output tokens, tool calls).
pub fn parse_events(raw: &str) -> Result<(String, u64, u64, u32), String> {
    let mut text = String::new();
    let mut input_tokens = 0u64;
    let mut output_tokens = 0u64;
    let mut tool_calls = 0u32;
    let mut saw_event = false;
    let mut error: Option<String> = None;

    for line in raw.lines() {
        let line = line.trim();
        if line.is_empty() || !line.starts_with('{') {
            continue;
        }
        let Ok(event) = Json::parse(line) else {
            // Non-JSON progress output is not part of the protocol.
            continue;
        };
        saw_event = true;

        if let Some(err) = event.get("error") {
            if !matches!(err, Json::Null) {
                let detail = err
                    .get("data")
                    .and_then(|d| d.get("message"))
                    .or_else(|| err.get("message"))
                    .and_then(Json::as_str)
                    .map(str::to_string)
                    .unwrap_or_else(|| format!("{err:?}"));
                error = Some(format!("opencode error: {}", truncate(&detail, 1000)));
            }
        }

        let kind = event.get("type").and_then(Json::as_str).unwrap_or("");
        match kind {
            "text" => {
                if let Some(t) = event
                    .get("part")
                    .and_then(|p| p.get("text"))
                    .and_then(Json::as_str)
                {
                    text.push_str(t);
                }
            }
            "step_finish" => {
                if let Some(tokens) = event.get("part").and_then(|p| p.get("tokens")) {
                    let (step_input, step_output) = usage(tokens);
                    input_tokens += step_input;
                    output_tokens += step_output;
                }
            }
            "tool_use" | "tool" => tool_calls += 1,
            _ => {}
        }
    }

    if !saw_event {
        return Err(format!(
            "opencode produced no JSON events: {}",
            truncate(raw, 500)
        ));
    }
    if text.trim().is_empty() {
        return Err(error.unwrap_or_else(|| {
            format!(
                "opencode returned no assistant text: {}",
                truncate(raw, 500)
            )
        }));
    }
    Ok((text, input_tokens, output_tokens, tool_calls))
}

pub fn cost(cfg: &AgentConfig, input_tokens: u64, output_tokens: u64) -> Option<f64> {
    if cfg.price_in.is_none() && cfg.price_out.is_none() {
        return None;
    }
    let pin = cfg.price_in.unwrap_or(0.0);
    let pout = cfg.price_out.unwrap_or(0.0);
    Some((input_tokens as f64 * pin + output_tokens as f64 * pout) / 1_000_000.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn agent_config() -> AgentConfig {
        AgentConfig {
            model: "opencode-go/test".to_string(),
            price_in: None,
            price_out: None,
            timeout_ms: 1_000,
            tools: true,
            max_steps: 10,
            max_repeat_tool_calls: 3,
            max_tokens: 1_000,
        }
    }

    #[test]
    fn guard_stops_identical_tool_calls() {
        let mut guard = Guard::new(&agent_config());
        let call = r#"{"type":"tool_use","part":{"tool":"shell","state":{"input":{"command":"app.exe"}}}}"#;
        guard.observe(call);
        guard.observe(call);
        assert!(guard.trip.is_none());
        guard.observe(call);
        assert!(guard.trip.as_deref().unwrap_or("").contains("shell"));
    }

    #[test]
    fn guard_allows_different_tool_inputs() {
        let mut guard = Guard::new(&agent_config());
        for command in ["one", "two", "three", "four"] {
            let call = r#"{"type":"tool_use","part":{"tool":"shell","state":{"input":{"command":"CMD"}}}}"#
                .replace("CMD", command);
            guard.observe(&call);
        }
        assert!(guard.trip.is_none());
    }

    #[test]
    fn guard_stops_at_step_limit() {
        let mut guard = Guard::new(&agent_config());
        let step = r#"{"type":"step_finish","part":{"tokens":{"input":1,"output":1}}}"#;
        for _ in 0..9 {
            guard.observe(step);
        }
        assert!(guard.trip.is_none());
        guard.observe(step);
        assert!(guard.trip.as_deref().unwrap_or("").contains("step"));
    }

    #[test]
    fn guard_stops_at_token_budget() {
        let mut cfg = agent_config();
        cfg.max_steps = 0;
        cfg.max_tokens = 100;
        let mut guard = Guard::new(&cfg);
        let step = r#"{"type":"step_finish","part":{"tokens":{"input":40,"output":10}}}"#;
        guard.observe(step);
        assert!(guard.trip.is_none());
        guard.observe(step);
        assert!(guard.trip.as_deref().unwrap_or("").contains("token budget"));
    }

    #[test]
    fn parses_text_and_usage() {
        let raw = concat!(
            "{\"type\":\"text\",\"part\":{\"type\":\"text\",\"text\":\"fn main() {}\"}}\n",
            "{\"type\":\"step_finish\",\"part\":{\"reason\":\"stop\",\"cost\":0,",
            "\"tokens\":{\"input\":100,\"output\":20,\"reasoning\":5,",
            "\"cache\":{\"read\":10,\"write\":2}}}}\n"
        );
        let (text, input, output, tools) = parse_events(raw).unwrap();
        assert_eq!(text, "fn main() {}");
        assert_eq!(input, 112);
        assert_eq!(output, 25);
        assert_eq!(tools, 0);
    }

    #[test]
    fn joins_multiple_text_parts_and_ignores_noise() {
        let raw = concat!(
            "server starting\n",
            "{\"type\":\"text\",\"part\":{\"text\":\"fn main() \"}}\n",
            "{\"type\":\"text\",\"part\":{\"text\":\"{ print(1); }\"}}\n"
        );
        let (text, _, _, _) = parse_events(raw).unwrap();
        assert_eq!(text, "fn main() { print(1); }");
    }

    #[test]
    fn reports_missing_text() {
        let raw = "{\"type\":\"step_finish\",\"part\":{\"tokens\":{\"input\":1}}}\n";
        let err = parse_events(raw).unwrap_err();
        assert!(err.contains("no assistant text"), "{err}");
    }

    #[test]
    fn reports_error_events() {
        let raw = "{\"type\":\"error\",\"error\":{\"data\":{\"message\":\"quota exceeded\"}}}\n";
        let err = parse_events(raw).unwrap_err();
        assert!(err.contains("quota exceeded"), "{err}");
    }

    #[test]
    fn writes_agent_config_with_tools_disabled() {
        let dir = std::env::temp_dir().join(format!(
            "xuan-opencode-config-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        write_config(&dir, "opencode-go/deepseek-v4.1-flash", false).unwrap();
        let text = fs::read_to_string(dir.join(".opencode").join("opencode.json")).unwrap();
        assert!(text.contains("\"tools\": { \"*\": false }"));
        assert!(text.contains("opencode-go/deepseek-v4.1-flash"));
        assert!(text.contains("\"no-think\""));
        assert!(text.contains("\"type\": \"disabled\""));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn writes_agent_config_with_tools_enabled() {
        let dir = std::env::temp_dir().join(format!(
            "xuan-opencode-tools-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        write_config(&dir, "opencode-go/deepseek-v4.1-flash", true).unwrap();
        let text = fs::read_to_string(dir.join(".opencode").join("opencode.json")).unwrap();
        assert!(text.contains("\"write\": true"));
        assert!(text.contains("\"bash\": true"));
        let _ = fs::remove_dir_all(&dir);
    }
}
