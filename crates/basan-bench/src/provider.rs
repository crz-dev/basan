use std::fs;
use std::path::Path;
use std::process::Command;
use std::time::Instant;

use crate::json::{escape, Json};
use crate::opencode::{self, AgentConfig};
use crate::target::Target;
use crate::tasks::Task;

pub struct ApiConfig {
    pub base_url: String,
    pub api_key: String,
    pub model: String,
    pub price_in: Option<f64>,
    pub price_out: Option<f64>,
}

pub enum Provider {
    /// Deterministic offline provider: renders each task's known-good fixture in
    /// the selected variant. This validates the full pipeline without an API key
    /// and must never be presented as a model measurement.
    Mock {
        fail_first: bool,
    },
    Api(ApiConfig),
    /// Runs `opencode run` with tools disabled, using the local OpenCode login.
    Agent(AgentConfig),
}

pub struct Generation {
    pub code: String,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub generation_ms: u128,
    pub tool_calls: u32,
}

impl Provider {
    pub fn label(&self) -> &'static str {
        match self {
            Provider::Mock { .. } => "mock",
            Provider::Api(_) => "api",
            Provider::Agent(_) => "agent",
        }
    }

    pub fn model(&self) -> &str {
        match self {
            Provider::Mock { .. } => "fixture",
            Provider::Api(c) => &c.model,
            Provider::Agent(c) => &c.model,
        }
    }

    pub fn cost(&self, input_tokens: u64, output_tokens: u64) -> Option<f64> {
        match self {
            Provider::Api(c) => price_cost(c.price_in, c.price_out, input_tokens, output_tokens),
            Provider::Agent(c) => opencode::cost(c, input_tokens, output_tokens),
            Provider::Mock { .. } => None,
        }
    }

    pub fn generate(
        &self,
        prompt: &str,
        task: &Task,
        target: Target,
        work: &Path,
        tag: &str,
    ) -> Result<Generation, String> {
        match self {
            Provider::Mock { fail_first } => {
                if *fail_first && tag.ends_with("attempt1") {
                    let code = if target.is_rust() {
                        "fn main() { println!(\"{}\", undefined_probe); }\n"
                    } else {
                        "fn main() { print(undefined_probe); }\n"
                    };
                    return Ok(Generation {
                        code: code.to_string(),
                        input_tokens: 0,
                        output_tokens: 0,
                        generation_ms: 0,
                        tool_calls: 0,
                    });
                }
                if target.is_rust() {
                    let code = task.rust_fixture.as_ref().ok_or_else(|| {
                        format!("task `{}` has no fixture.rs for the mock provider", task.id)
                    })?;
                    return Ok(Generation {
                        code: code.clone(),
                        input_tokens: 0,
                        output_tokens: 0,
                        generation_ms: 0,
                        tool_calls: 0,
                    });
                }
                let Target::Xuan(variant) = target else {
                    unreachable!()
                };
                let fixture = task.fixture.as_ref().ok_or_else(|| {
                    format!("task `{}` has no fixture.xn for the mock provider", task.id)
                })?;
                if !task.files.is_empty() {
                    // Multi-file fixtures are marker bundles; the runner splits
                    // and compiles them.
                    return Ok(Generation {
                        code: fixture.clone(),
                        input_tokens: 0,
                        output_tokens: 0,
                        generation_ms: 0,
                        tool_calls: 0,
                    });
                }
                let code = if task.modules.is_empty() {
                    let compiled = basan_core::compile_to_rust(fixture).map_err(|ds| {
                        format!(
                            "mock fixture does not compile:\n{}",
                            basan_core::diag::render(&ds)
                        )
                    })?;
                    basan_core::render::render_module(&compiled.compiled.checked, variant)
                } else {
                    // Validate the import graph, but return the source verbatim:
                    // rendering a loaded project inlines imported functions, and
                    // recompiling that next to the staged modules would define
                    // them twice.
                    let dir = work.join(format!("{tag}-mock-fixture"));
                    std::fs::create_dir_all(&dir)
                        .map_err(|e| format!("cannot create mock fixture dir: {e}"))?;
                    for (name, text) in &task.modules {
                        std::fs::write(dir.join(name), text)
                            .map_err(|e| format!("cannot write mock module {name}: {e}"))?;
                    }
                    let entry = dir.join("candidate.xn");
                    std::fs::write(&entry, fixture)
                        .map_err(|e| format!("cannot write mock fixture: {e}"))?;
                    basan_core::compile_file(&entry).map_err(|ds| {
                        format!(
                            "mock fixture does not compile:\n{}",
                            basan_core::diag::render(&ds)
                        )
                    })?;
                    fixture.clone()
                };
                Ok(Generation {
                    code,
                    input_tokens: 0,
                    output_tokens: 0,
                    generation_ms: 0,
                    tool_calls: 0,
                })
            }
            Provider::Api(cfg) => generate_api(cfg, prompt, work, tag),
            Provider::Agent(cfg) => opencode::generate(cfg, prompt, task, target, work, tag),
        }
    }
}

fn price_cost(
    price_in: Option<f64>,
    price_out: Option<f64>,
    input_tokens: u64,
    output_tokens: u64,
) -> Option<f64> {
    if price_in.is_none() && price_out.is_none() {
        return None;
    }
    let pin = price_in.unwrap_or(0.0);
    let pout = price_out.unwrap_or(0.0);
    Some((input_tokens as f64 * pin + output_tokens as f64 * pout) / 1_000_000.0)
}

fn generate_api(
    cfg: &ApiConfig,
    prompt: &str,
    work: &Path,
    tag: &str,
) -> Result<Generation, String> {
    fs::create_dir_all(work).map_err(|e| format!("cannot create work dir: {e}"))?;
    let body_path = work.join(format!("{tag}-request.json"));
    let raw_path = work.join(format!("{tag}-response.json"));

    let body = format!(
        "{{\"model\":\"{}\",\"messages\":[{{\"role\":\"user\",\"content\":\"{}\"}}],\"temperature\":0,\"max_tokens\":4096}}",
        escape(&cfg.model),
        escape(prompt)
    );
    fs::write(&body_path, &body).map_err(|e| format!("cannot write request: {e}"))?;

    let url = if cfg.base_url.ends_with("/chat/completions") {
        cfg.base_url.clone()
    } else {
        format!("{}/chat/completions", cfg.base_url.trim_end_matches('/'))
    };

    let started = Instant::now();
    let output = Command::new("curl")
        .arg("-sS")
        .arg("--max-time")
        .arg("180")
        .arg("-X")
        .arg("POST")
        .arg(&url)
        .arg("-H")
        .arg("Content-Type: application/json")
        .arg("-H")
        .arg(format!("Authorization: Bearer {}", cfg.api_key))
        .arg("--data-binary")
        .arg(format!("@{}", body_path.display()))
        .output()
        .map_err(|e| format!("failed to launch curl (is it installed and on PATH?): {e}"))?;
    let elapsed = started.elapsed().as_millis();

    let raw = String::from_utf8_lossy(&output.stdout).to_string();
    fs::write(&raw_path, &raw).ok();

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "curl failed ({}): {}",
            output.status.code().unwrap_or(-1),
            stderr.trim()
        ));
    }
    if raw.trim().is_empty() {
        return Err("curl returned an empty response".to_string());
    }

    let json = Json::parse(&raw).map_err(|e| format!("invalid JSON response: {e}"))?;
    if let Some(err) = json.get("error") {
        let message = err
            .get("message")
            .and_then(Json::as_str)
            .unwrap_or("unknown API error");
        return Err(format!("API error: {message}"));
    }

    let content = json
        .get("choices")
        .and_then(Json::as_array)
        .and_then(|a| a.first())
        .and_then(|c| c.get("message"))
        .and_then(|m| m.get("content"))
        .and_then(Json::as_str)
        .ok_or_else(|| {
            format!(
                "response has no choices[0].message.content: {}",
                truncate(&raw, 500)
            )
        })?;

    let usage = json.get("usage");
    let input_tokens = usage
        .and_then(|u| u.get("prompt_tokens").or_else(|| u.get("input_tokens")))
        .and_then(Json::as_u64)
        .unwrap_or(0);
    let output_tokens = usage
        .and_then(|u| {
            u.get("completion_tokens")
                .or_else(|| u.get("output_tokens"))
        })
        .and_then(Json::as_u64)
        .unwrap_or(0);

    Ok(Generation {
        code: extract_code(content),
        input_tokens,
        output_tokens,
        generation_ms: elapsed,
        tool_calls: 0,
    })
}

/// Models often wrap code in fences despite instructions. Accept the first
/// fenced block if present, otherwise use the whole reply.
pub fn extract_code(content: &str) -> String {
    let text = content.trim();
    if text.contains("=== file:") {
        return text.to_string();
    }
    // Multi-file replies often use one fenced block per file.
    if text.matches("```").count() >= 4 {
        return text.to_string();
    }
    if let Some(start) = text.find("```") {
        let rest = &text[start + 3..];
        let body_start = match rest.find('\n') {
            Some(i) => i + 1,
            None => 0,
        };
        let body = &rest[body_start..];
        if let Some(end) = body.find("```") {
            return body[..end].trim().to_string();
        }
        return body.trim().to_string();
    }
    text.to_string()
}

pub fn truncate(s: &str, max: usize) -> String {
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

    #[test]
    fn extracts_fenced_code() {
        let reply = "Here you go:\n```xuan\nfn main() { print(1); }\n```\nDone.";
        assert_eq!(extract_code(reply), "fn main() { print(1); }");
    }

    #[test]
    fn extracts_unlabeled_fence() {
        let reply = "```\nfn main() {}\n```";
        assert_eq!(extract_code(reply), "fn main() {}");
    }

    #[test]
    fn keeps_plain_reply() {
        assert_eq!(extract_code("  fn main() {}\n"), "fn main() {}");
    }

    #[test]
    fn agent_provider_reports_label_model_and_cost() {
        let provider = Provider::Agent(AgentConfig {
            model: "opencode-go/deepseek-v4.1-flash".to_string(),
            price_in: Some(1.0),
            price_out: Some(2.0),
            timeout_ms: 1000,
            tools: false,
            max_steps: 0,
            max_repeat_tool_calls: 0,
            max_tokens: 0,
        });
        assert_eq!(provider.label(), "agent");
        assert_eq!(provider.model(), "opencode-go/deepseek-v4.1-flash");
        let cost = provider.cost(1_000_000, 1_000_000).unwrap();
        assert!((cost - 3.0).abs() < 1e-9);
        assert_eq!(
            Provider::Agent(AgentConfig {
                model: "m".to_string(),
                price_in: None,
                price_out: None,
                timeout_ms: 1000,
                tools: false,
                max_steps: 0,
                max_repeat_tool_calls: 0,
                max_tokens: 0,
            })
            .cost(10, 10),
            None
        );
    }
}
