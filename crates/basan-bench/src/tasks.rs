use crate::json::Json;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct Task {
    pub id: String,
    pub title: String,
    pub kind: String,
    /// Benchmark suite: `core` (default) or `feature`, `project`, `lsp`.
    pub suite: String,
    pub tags: Vec<String>,
    pub spec: String,
    pub expected_lines: Vec<String>,
    pub start_code: Option<String>,
    /// A known-good English solution, used only by the offline mock provider.
    pub fixture: Option<String>,
    /// Plain Rust baseline starting code and solution, used by the `rust` target.
    pub rust_start: Option<String>,
    pub rust_fixture: Option<String>,
    /// Optional Chinese template used by the compact prompt. Comments in the
    /// template are hints the model fills in.
    pub skeleton_zh: Option<String>,
    pub max_attempts: u32,
    pub timeout_ms: u64,
    /// Extra process arguments passed to the compiled program. Lets app-shaped
    /// tasks exercise real CLI parsing without a shell wrapper.
    pub args: Vec<String>,
    /// Optional stdin text fed to the compiled program.
    pub stdin: Option<String>,
    /// Read-only modules staged next to the entry file so `import "x.xn"`
    /// works. The model edits only the entry file.
    pub modules: Vec<(String, String)>,
    /// Model-authored files for a multi-file task. Empty means single-file.
    pub files: Vec<String>,
    /// Entry file for a multi-file task (default `main.xn`).
    pub entry: String,
}

impl Task {
    pub fn expected_stdout(&self) -> String {
        if self.expected_lines.is_empty() {
            String::new()
        } else {
            format!("{}\n", self.expected_lines.join("\n"))
        }
    }
}

pub fn load_all(root: &Path) -> Result<Vec<Task>, String> {
    let mut dirs: Vec<PathBuf> = fs::read_dir(root)
        .map_err(|e| format!("cannot read tasks dir {}: {e}", root.display()))?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort();

    let mut tasks = Vec::new();
    for dir in dirs {
        let manifest = dir.join("task.json");
        if !manifest.exists() {
            continue;
        }
        tasks.push(load_one(&dir, &manifest)?);
    }
    if tasks.is_empty() {
        return Err(format!("no tasks found under {}", root.display()));
    }
    Ok(tasks)
}

fn load_one(dir: &Path, manifest: &Path) -> Result<Task, String> {
    let text = fs::read_to_string(manifest)
        .map_err(|e| format!("cannot read {}: {e}", manifest.display()))?;
    let json = Json::parse(&text).map_err(|e| format!("{}: {e}", manifest.display()))?;

    let id = str_field(&json, "id")?.to_string();
    let title = json
        .get("title")
        .and_then(Json::as_str)
        .unwrap_or(&id)
        .to_string();
    let kind = json
        .get("kind")
        .and_then(Json::as_str)
        .unwrap_or("implement")
        .to_string();
    let suite = json
        .get("suite")
        .and_then(Json::as_str)
        .unwrap_or("core")
        .to_string();
    let tags = match json.get("tags").and_then(Json::as_array) {
        Some(values) => values
            .iter()
            .map(|value| {
                value
                    .as_str()
                    .map(str::to_string)
                    .ok_or_else(|| format!("{manifest:?}: tags must contain strings"))
            })
            .collect::<Result<Vec<_>, _>>()?,
        None => Vec::new(),
    };
    let spec = str_field(&json, "spec")?.to_string();
    let expected = json
        .get("expected_stdout")
        .and_then(Json::as_array)
        .ok_or_else(|| format!("{manifest:?}: expected_stdout must be an array"))?;
    let expected_lines = expected
        .iter()
        .map(|v| {
            v.as_str()
                .map(str::to_string)
                .ok_or_else(|| format!("{manifest:?}: expected_stdout must contain strings"))
        })
        .collect::<Result<Vec<_>, _>>()?;

    let start_path = dir.join("start.xn");
    let start_code = if start_path.exists() {
        Some(
            fs::read_to_string(&start_path)
                .map_err(|e| format!("cannot read {}: {e}", start_path.display()))?,
        )
    } else {
        None
    };
    let fixture_path = dir.join("fixture.xn");
    let fixture = if fixture_path.exists() {
        Some(
            fs::read_to_string(&fixture_path)
                .map_err(|e| format!("cannot read {}: {e}", fixture_path.display()))?,
        )
    } else {
        None
    };

    let rust_start_path = dir.join("start.rs");
    let rust_start = if rust_start_path.exists() {
        Some(
            fs::read_to_string(&rust_start_path)
                .map_err(|e| format!("cannot read {}: {e}", rust_start_path.display()))?,
        )
    } else {
        None
    };
    let rust_fixture_path = dir.join("fixture.rs");
    let rust_fixture = if rust_fixture_path.exists() {
        Some(
            fs::read_to_string(&rust_fixture_path)
                .map_err(|e| format!("cannot read {}: {e}", rust_fixture_path.display()))?,
        )
    } else {
        None
    };

    let skeleton_path = dir.join("skeleton.zh.xn");
    let skeleton_zh = if skeleton_path.exists() {
        Some(
            fs::read_to_string(&skeleton_path)
                .map_err(|e| format!("cannot read {}: {e}", skeleton_path.display()))?,
        )
    } else {
        None
    };

    let args = match json.get("args").and_then(Json::as_array) {
        Some(values) => values
            .iter()
            .map(|value| {
                value
                    .as_str()
                    .map(str::to_string)
                    .ok_or_else(|| format!("{manifest:?}: args must contain strings"))
            })
            .collect::<Result<Vec<_>, _>>()?,
        None => Vec::new(),
    };
    let stdin = json
        .get("stdin")
        .and_then(Json::as_str)
        .map(str::to_string);

    let modules = match json.get("modules").and_then(Json::as_array) {
        Some(values) => values
            .iter()
            .map(|value| {
                let name = value
                    .as_str()
                    .ok_or_else(|| format!("{manifest:?}: modules must contain strings"))?;
                let path = dir.join(name);
                let text = fs::read_to_string(&path)
                    .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
                Ok((name.to_string(), text))
            })
            .collect::<Result<Vec<_>, String>>()?,
        None => Vec::new(),
    };

    let files = match json.get("files").and_then(Json::as_array) {
        Some(values) => values
            .iter()
            .map(|value| {
                value
                    .as_str()
                    .map(str::to_string)
                    .ok_or_else(|| format!("{manifest:?}: files must contain strings"))
            })
            .collect::<Result<Vec<_>, _>>()?,
        None => Vec::new(),
    };
    let entry = json
        .get("entry")
        .and_then(Json::as_str)
        .map(str::to_string)
        .unwrap_or_else(|| {
            if files.is_empty() {
                "candidate.xn".to_string()
            } else {
                "main.xn".to_string()
            }
        });

    Ok(Task {
        id,
        title,
        kind,
        suite,
        tags,
        spec,
        expected_lines,
        start_code,
        fixture,
        rust_start,
        rust_fixture,
        skeleton_zh,
        max_attempts: json.get("max_attempts").and_then(Json::as_u64).unwrap_or(2) as u32,
        timeout_ms: json
            .get("timeout_ms")
            .and_then(Json::as_u64)
            .unwrap_or(5000),
        args,
        stdin,
        modules,
        files,
        entry,
    })
}

fn str_field<'a>(json: &'a Json, name: &str) -> Result<&'a str, String> {
    json.get(name)
        .and_then(Json::as_str)
        .ok_or_else(|| format!("task.json: missing string field `{name}`"))
}
