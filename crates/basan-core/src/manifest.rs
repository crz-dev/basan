//! Minimal `basan.toml` project manifest.
//!
//! Xuan has no TOML dependency, so only the subset needed for builds is read:
//! `[package] name` and `[dependencies]` with a version string or a `path`
//! table. Unknown keys and sections are ignored so a project can grow into a
//! richer manifest later.

use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Manifest {
    pub name: Option<String>,
    pub dependencies: Vec<Dependency>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dependency {
    pub name: String,
    pub version: Option<String>,
    /// Already resolved to an absolute path when read from a manifest.
    pub path: Option<PathBuf>,
}

impl Manifest {
    pub fn has_deps(&self) -> bool {
        !self.dependencies.is_empty()
    }

    /// Emit the Cargo manifest for a generated crate.
    pub fn cargo_toml(&self, crate_name: &str) -> String {
        let mut out = format!(
            "[package]\nname = \"{}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n\
             [[bin]]\nname = \"{}\"\npath = \"src/main.rs\"\n\n\
             [profile.dev]\nopt-level = 2\n\n\
             [profile.release]\ncodegen-units = 1\nlto = \"thin\"\nstrip = true\n\n\
             [workspace]\n",
            escape(crate_name),
            escape(crate_name)
        );
        if !self.dependencies.is_empty() {
            out.push_str("\n[dependencies]\n");
            for dep in &self.dependencies {
                match (&dep.path, &dep.version) {
                    (Some(path), _) => out.push_str(&format!(
                        "{} = {{ path = \"{}\" }}\n",
                        dep.name,
                        escape(&plain(path))
                    )),
                    (None, Some(version)) => {
                        out.push_str(&format!("{} = \"{}\"\n", dep.name, escape(version)))
                    }
                    (None, None) => {}
                }
            }
        }
        out
    }
}

/// Read `basan.toml` from a project root, if present.
pub fn read(root: &Path) -> Result<Option<Manifest>, String> {
    let path = root.join("basan.toml");
    if !path.exists() {
        return Ok(None);
    }
    let text = fs::read_to_string(&path)
        .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    parse(&text, root).map(Some).map_err(|e| format!("{}: {e}", path.display()))
}

pub fn parse(text: &str, base: &Path) -> Result<Manifest, String> {
    let mut manifest = Manifest::default();
    let mut section = String::new();
    for (index, raw) in text.lines().enumerate() {
        let line = strip_comment(raw).trim();
        if line.is_empty() {
            continue;
        }
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            section = name.trim().to_string();
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            return Err(format!("line {}: expected `key = value`", index + 1));
        };
        let key = key.trim().trim_matches('"').to_string();
        let value = value.trim();
        match section.as_str() {
            "package" if key == "name" => {
                manifest.name = Some(string_value(value)?);
            }
            "dependencies" => {
                manifest.dependencies.push(dependency(&key, value, base)?);
            }
            _ => {}
        }
    }
    Ok(manifest)
}

fn dependency(name: &str, value: &str, base: &Path) -> Result<Dependency, String> {
    if value.starts_with('{') {
        let Some(path) = find_table_key(value, "path") else {
            return Err(format!(
                "dependency `{name}` uses a table without a `path`; version tables are not supported yet"
            ));
        };
        let joined = base.join(path);
        let resolved = fs::canonicalize(&joined).unwrap_or(joined);
        return Ok(Dependency {
            name: name.to_string(),
            version: None,
            path: Some(resolved),
        });
    }
    Ok(Dependency {
        name: name.to_string(),
        version: Some(string_value(value)?),
        path: None,
    })
}

/// Pull `path = "..."` out of a one-line inline table. Deliberately small: it
/// is only used for dependency entries.
fn find_table_key(table: &str, wanted: &str) -> Option<String> {
    let inner = table.trim().trim_start_matches('{').trim_end_matches('}');
    for part in split_table(inner) {
        let (key, value) = part.split_once('=')?;
        if key.trim().trim_matches('"') == wanted {
            return string_value(value.trim()).ok();
        }
    }
    None
}

/// Split comma-separated table entries, respecting quotes.
fn split_table(text: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut in_string = false;
    let mut escaped = false;
    for c in text.chars() {
        if in_string {
            current.push(c);
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                in_string = false;
            }
        } else if c == '"' {
            in_string = true;
            current.push(c);
        } else if c == ',' {
            parts.push(current.trim().to_string());
            current.clear();
        } else {
            current.push(c);
        }
    }
    if !current.trim().is_empty() {
        parts.push(current.trim().to_string());
    }
    parts
}

fn strip_comment(line: &str) -> &str {
    let mut in_string = false;
    let mut escaped = false;
    for (i, c) in line.char_indices() {
        if in_string {
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                in_string = false;
            }
        } else if c == '"' {
            in_string = true;
        } else if c == '#' {
            return &line[..i];
        }
    }
    line
}

fn string_value(value: &str) -> Result<String, String> {
    let value = value.trim();
    if let Some(inner) = value.strip_prefix('"').and_then(|v| v.strip_suffix('"')) {
        let mut out = String::new();
        let mut chars = inner.chars();
        while let Some(c) = chars.next() {
            if c == '\\' {
                match chars.next() {
                    Some('"') => out.push('"'),
                    Some('\\') => out.push('\\'),
                    Some(other) => out.push(other),
                    None => return Err("unterminated escape".to_string()),
                }
            } else {
                out.push(c);
            }
        }
        Ok(out)
    } else if !value.is_empty() {
        // Be forgiving: `serde_json = 1.0` is accepted as a version string.
        Ok(value.to_string())
    } else {
        Err("expected a string value".to_string())
    }
}

fn escape(value: &str) -> String {
    value.replace('\\', "\\\\").replace('"', "\\\"")
}

/// `canonicalize` on Windows returns verbatim paths (`\\?\C:\...`). Cargo
/// accepts them, but they are noisy and break some tools, so strip the prefix.
fn plain(path: &Path) -> String {
    let text = path.display().to_string();
    if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        return format!(r"\\{rest}");
    }
    if let Some(rest) = text.strip_prefix(r"\\?\") {
        return rest.to_string();
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_versions_and_path_dependencies() {
        let dir = std::env::temp_dir().join(format!("xuan-manifest-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("vendor")).unwrap();
        let text = "\
# project
[package]
name = \"demo\"

[dependencies]
serde_json = \"1.0\"
shimlib = { path = \"vendor\" }
";
        let manifest = parse(text, &dir).unwrap();
        assert_eq!(manifest.name.as_deref(), Some("demo"));
        assert_eq!(manifest.dependencies.len(), 2);
        assert_eq!(manifest.dependencies[0].version.as_deref(), Some("1.0"));
        assert!(manifest.dependencies[1].path.is_some());
        let cargo = manifest.cargo_toml("demo");
        assert!(cargo.contains("serde_json = \"1.0\""), "{cargo}");
        assert!(cargo.contains("shimlib = { path ="), "{cargo}");
        assert!(cargo.contains("[[bin]]"), "{cargo}");
        assert!(cargo.contains("[profile.dev]"), "{cargo}");
        assert!(cargo.contains("opt-level = 2"), "{cargo}");
        assert!(cargo.contains("[profile.release]"), "{cargo}");
        assert!(cargo.contains("lto = \"thin\""), "{cargo}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn comments_inside_strings_survive() {
        let manifest = parse("[package]\nname = \"a#b\" # trailing\n", Path::new(".")).unwrap();
        assert_eq!(manifest.name.as_deref(), Some("a#b"));
    }
}
