use crate::json::{escape, Json};
use std::fs;
use std::path::Path;

#[derive(Clone, Debug)]
pub struct Record {
    pub task: String,
    pub kind: String,
    pub variant: String,
    pub run: u32,
    pub provider: String,
    pub model: String,
    pub success: bool,
    pub compile_ok: bool,
    pub rustc_ok: bool,
    pub tests_ok: bool,
    pub attempts: u32,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cost_usd: Option<f64>,
    pub elapsed_ms: u128,
    pub generation_ms: u128,
    pub tool_calls: u32,
    pub error: Option<String>,
}

impl Record {
    pub fn json_object(&self) -> String {
        format!(
            concat!(
                "{{\"task\":\"{}\",\"kind\":\"{}\",\"variant\":\"{}\",\"run\":{},",
                "\"provider\":\"{}\",\"model\":\"{}\",\"success\":{},",
                "\"compile_ok\":{},\"rustc_ok\":{},\"tests_ok\":{},",
                "\"attempts\":{},\"input_tokens\":{},\"output_tokens\":{},",
                "\"cost_usd\":{},\"elapsed_ms\":{},\"generation_ms\":{},",
                "\"tool_calls\":{},\"error\":{}}}"
            ),
            escape(&self.task),
            escape(&self.kind),
            escape(&self.variant),
            self.run,
            escape(&self.provider),
            escape(&self.model),
            self.success,
            self.compile_ok,
            self.rustc_ok,
            self.tests_ok,
            self.attempts,
            self.input_tokens,
            self.output_tokens,
            match self.cost_usd {
                Some(c) => format!("{c:.8}"),
                None => "null".to_string(),
            },
            self.elapsed_ms,
            self.generation_ms,
            self.tool_calls,
            match &self.error {
                Some(e) => format!("\"{}\"", escape(e)),
                None => "null".to_string(),
            }
        )
    }

    pub fn json_line(&self) -> String {
        self.json_object()
    }

    pub fn from_json(v: &Json) -> Result<Record, String> {
        fn req_str(v: &Json, k: &str) -> Result<String, String> {
            v.get(k)
                .and_then(Json::as_str)
                .map(str::to_string)
                .ok_or_else(|| format!("missing string field `{k}`"))
        }
        fn req_u64(v: &Json, k: &str) -> Result<u64, String> {
            v.get(k)
                .and_then(Json::as_u64)
                .ok_or_else(|| format!("missing integer field `{k}`"))
        }
        let success = v
            .get("success")
            .and_then(Json::as_bool)
            .ok_or("missing boolean field `success`")?;
        let error = match v.get("error") {
            Some(Json::Null) | None => None,
            Some(Json::Str(s)) => Some(s.clone()),
            _ => return Err("`error` must be a string or null".to_string()),
        };
        let cost_usd = match v.get("cost_usd") {
            Some(Json::Null) | None => None,
            Some(Json::Num(_)) => v.get("cost_usd").and_then(Json::as_f64),
            _ => return Err("`cost_usd` must be a number or null".to_string()),
        };
        Ok(Record {
            task: req_str(v, "task")?,
            kind: v
                .get("kind")
                .and_then(Json::as_str)
                .unwrap_or("implement")
                .to_string(),
            variant: req_str(v, "variant")?,
            run: req_u64(v, "run")? as u32,
            provider: req_str(v, "provider")?,
            model: req_str(v, "model")?,
            success,
            compile_ok: v
                .get("compile_ok")
                .and_then(Json::as_bool)
                .unwrap_or(success),
            rustc_ok: v.get("rustc_ok").and_then(Json::as_bool).unwrap_or(success),
            tests_ok: v.get("tests_ok").and_then(Json::as_bool).unwrap_or(success),
            attempts: req_u64(v, "attempts")? as u32,
            input_tokens: req_u64(v, "input_tokens")?,
            output_tokens: req_u64(v, "output_tokens")?,
            cost_usd,
            elapsed_ms: req_u64(v, "elapsed_ms")? as u128,
            generation_ms: v.get("generation_ms").and_then(Json::as_u64).unwrap_or(0) as u128,
            tool_calls: v.get("tool_calls").and_then(Json::as_u64).unwrap_or(0) as u32,
            error,
        })
    }
}

/// Load benchmark records from the JSONL format written by `xuan-bench`.
pub fn load_jsonl(path: &Path) -> Result<Vec<Record>, String> {
    let text =
        fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let mut records = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let json = Json::parse(line).map_err(|e| format!("{}:{}: {e}", path.display(), i + 1))?;
        let record =
            Record::from_json(&json).map_err(|e| format!("{}:{}: {e}", path.display(), i + 1))?;
        records.push(record);
    }
    if records.is_empty() {
        return Err(format!("{} contains no records", path.display()));
    }
    Ok(records)
}

struct Stats {
    runs: u32,
    successes: u32,
    first_try_successes: u32,
    compiles: u32,
    attempts: u64,
    input_tokens: u64,
    output_tokens: u64,
    cost: Option<f64>,
    elapsed_ms: u128,
    generation_ms: u128,
}

impl Stats {
    fn new() -> Self {
        Stats {
            runs: 0,
            successes: 0,
            first_try_successes: 0,
            compiles: 0,
            attempts: 0,
            input_tokens: 0,
            output_tokens: 0,
            cost: None,
            elapsed_ms: 0,
            generation_ms: 0,
        }
    }

    fn add(&mut self, r: &Record) {
        self.runs += 1;
        if r.success {
            self.successes += 1;
            if r.attempts == 1 {
                self.first_try_successes += 1;
            }
        }
        if r.compile_ok {
            self.compiles += 1;
        }
        self.attempts += r.attempts as u64;
        self.input_tokens += r.input_tokens;
        self.output_tokens += r.output_tokens;
        if let Some(c) = r.cost_usd {
            *self.cost.get_or_insert(0.0) += c;
        }
        self.elapsed_ms += r.elapsed_ms;
        self.generation_ms += r.generation_ms;
    }

    fn rate(successes: u32, runs: u32) -> String {
        if runs == 0 {
            "-".to_string()
        } else {
            format!("{:.0}%", successes as f64 * 100.0 / runs as f64)
        }
    }

    fn mean_tokens(&self) -> String {
        if self.runs == 0 {
            "-".to_string()
        } else {
            format!(
                "{:.0}",
                (self.input_tokens + self.output_tokens) as f64 / self.runs as f64
            )
        }
    }

    fn mean_token_pair(&self) -> String {
        if self.runs == 0 {
            "-".to_string()
        } else {
            format!(
                "{:.0}/{:.0}",
                self.input_tokens as f64 / self.runs as f64,
                self.output_tokens as f64 / self.runs as f64
            )
        }
    }

    fn mean_generation(&self) -> String {
        if self.runs == 0 {
            "-".to_string()
        } else {
            format!("{}ms", self.generation_ms / self.runs as u128)
        }
    }

    fn cost_per_success(&self) -> String {
        match (self.cost, self.successes) {
            (Some(c), n) if n > 0 => format!("${:.5}", c / n as f64),
            (Some(_), _) => "-".to_string(),
            _ => "-".to_string(),
        }
    }

    fn mean_attempts(&self) -> String {
        if self.runs == 0 {
            "-".to_string()
        } else {
            format!("{:.2}", self.attempts as f64 / self.runs as f64)
        }
    }

    fn mean_time(&self) -> String {
        if self.runs == 0 {
            "-".to_string()
        } else {
            format!("{}ms", self.elapsed_ms / self.runs as u128)
        }
    }
}

pub fn markdown(records: &[Record], provider: &str, model: &str) -> String {
    let mut out = String::new();
    out.push_str("# Xuan benchmark run\n\n");
    out.push_str(&format!("- Provider: `{provider}`\n- Model: `{model}`\n"));
    out.push_str(&format!("- Runs: {}\n", records.len()));
    if provider == "mock" {
        out.push_str(
            "\n> **Mock provider**: solutions come from checked-in fixtures. These results validate the harness and checking pipeline; they are not model measurements.\n",
        );
    }
    out.push('\n');

    let mut variants: Vec<&str> = Vec::new();
    for r in records {
        if !variants.contains(&r.variant.as_str()) {
            variants.push(&r.variant);
        }
    }

    out.push_str("| variant | runs | pass | pass@1 | compile | attempts/run | tokens in/out | tokens/run | gen/run | time/run | cost/success |\n");
    out.push_str("|---|---|---|---|---|---|---|---|---|---|---|\n");
    let mut total = Stats::new();
    for v in &variants {
        let mut s = Stats::new();
        for r in records.iter().filter(|r| r.variant == *v) {
            s.add(r);
            total.add(r);
        }
        out.push_str(&format!(
            "| {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} |\n",
            v,
            s.runs,
            Stats::rate(s.successes, s.runs),
            Stats::rate(s.first_try_successes, s.runs),
            Stats::rate(s.compiles, s.runs),
            s.mean_attempts(),
            s.mean_token_pair(),
            s.mean_tokens(),
            s.mean_generation(),
            s.mean_time(),
            s.cost_per_success()
        ));
    }
    out.push_str(&format!(
        "| **total** | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} |\n",
        total.runs,
        Stats::rate(total.successes, total.runs),
        Stats::rate(total.first_try_successes, total.runs),
        Stats::rate(total.compiles, total.runs),
        total.mean_attempts(),
        total.mean_token_pair(),
        total.mean_tokens(),
        total.mean_generation(),
        total.mean_time(),
        total.cost_per_success()
    ));

    out.push_str("\n## Per-task consistency\n\n");
    out.push_str("| task | variant | runs | pass | pass@1 | attempts/run | tokens/run |\n");
    out.push_str("|---|---|---|---|---|---|---|\n");
    let mut pairs: Vec<(String, String)> = Vec::new();
    for r in records {
        let key = (r.task.clone(), r.variant.clone());
        if !pairs.contains(&key) {
            pairs.push(key);
        }
    }
    for (task, variant) in &pairs {
        let mut s = Stats::new();
        for r in records
            .iter()
            .filter(|r| r.task == *task && r.variant == *variant)
        {
            s.add(r);
        }
        out.push_str(&format!(
            "| {} | {} | {} | {} | {} | {} | {} |\n",
            task,
            variant,
            s.runs,
            Stats::rate(s.successes, s.runs),
            Stats::rate(s.first_try_successes, s.runs),
            s.mean_attempts(),
            s.mean_tokens()
        ));
    }

    let failures: Vec<&Record> = records.iter().filter(|r| !r.success).collect();
    if failures.is_empty() {
        out.push_str("\nAll runs passed.\n");
    } else {
        out.push_str("\n## Failures\n\n");
        for r in failures {
            let reason = r
                .error
                .as_deref()
                .unwrap_or("unknown failure")
                .lines()
                .next()
                .unwrap_or("");
            out.push_str(&format!(
                "- `{}` / {} / run {}: {} (attempts {})\n",
                r.task, r.variant, r.run, reason, r.attempts
            ));
        }
    }
    out
}
