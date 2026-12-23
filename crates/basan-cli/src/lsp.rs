//! A small stdio language server: diagnostics, formatting and hover.
//!
//! It speaks the subset of LSP needed by editors: full-text document sync,
//! publishDiagnostics, textDocument/formatting and textDocument/hover.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};

use basan_core::ast::{FnDecl, Module};
use basan_core::lexer::Tok;
use basan_core::Span;
use basan_core::diag::Diag;
use basan_core::lang::{self, Keyword};
use basan_core::load::FileRange;
use basan_core::{render as render_src, Variant};

use crate::json::{self, Value};

pub fn run(variant_id: &str) -> Result<(), u8> {
    let Some(variant) = lang::variant(variant_id) else {
        eprintln!("basan: unknown variant `{variant_id}` (expected en, zh or hy)");
        return Err(2);
    };
    let stdin = io::stdin();
    let mut reader = stdin.lock();
    let stdout = io::stdout();
    let mut writer = stdout.lock();
    let mut documents: HashMap<String, String> = HashMap::new();

    while let Some(body) = read_message(&mut reader)? {
        let message = match json::parse(&body) {
            Ok(message) => message,
            Err(error) => {
                eprintln!("basan lsp: bad JSON: {error}");
                continue;
            }
        };
        let method = message.get("method").and_then(Value::as_str).unwrap_or("");
        let id = message.get("id").cloned();
        let params = message.get("params").cloned().unwrap_or(Value::Null);

        match method {
            "initialize" => {
                let result = json::obj(vec![
                    (
                        "capabilities",
                        json::obj(vec![
                            (
                                "textDocumentSync",
                                json::obj(vec![
                                    ("openClose", json::bool(true)),
                                    ("change", json::int(1)),
                                    (
                                        "save",
                                        json::obj(vec![("includeText", json::bool(true))]),
                                    ),
                                ]),
                            ),
                            ("hoverProvider", json::bool(true)),
                            ("definitionProvider", json::bool(true)),
                            ("referencesProvider", json::bool(true)),
                            ("renameProvider", json::bool(true)),
                            (
                                "completionProvider",
                                json::obj(vec![
                                    (
                                        "triggerCharacters",
                                        json::arr(vec![json::str("."), json::str(":")]),
                                    ),
                                    ("resolveProvider", json::bool(false)),
                                ]),
                            ),
                            ("documentFormattingProvider", json::bool(true)),
                        ]),
                    ),
                    (
                        "serverInfo",
                        json::obj(vec![
                            ("name", json::str("basan")),
                            ("version", json::str(env!("CARGO_PKG_VERSION"))),
                        ]),
                    ),
                ]);
                reply(&mut writer, id, result);
            }
            "initialized" | "workspace/didChangeConfiguration" | "$/cancelRequest" => {}
            "shutdown" => reply(&mut writer, id, Value::Null),
            "exit" => break,
            "textDocument/didOpen" => {
                let Some(text_document) = params.get("textDocument") else {
                    continue;
                };
                let (Some(uri), Some(text)) = (
                    text_document.get("uri").and_then(Value::as_str),
                    text_document.get("text").and_then(Value::as_str),
                ) else {
                    continue;
                };
                documents.insert(uri.to_string(), text.to_string());
                let analysis = analysis(uri, text);
                publish(&mut writer, uri, text, &analysis.diags).map_err(|_| 1)?;
            }
            "textDocument/didChange" => {
                let Some(uri) = params
                    .get("textDocument")
                    .and_then(|doc| doc.get("uri"))
                    .and_then(Value::as_str)
                else {
                    continue;
                };
                let Some(changes) = params.get("contentChanges").and_then(Value::as_array) else {
                    continue;
                };
                let Some(text) = changes
                    .last()
                    .and_then(|change| change.get("text"))
                    .and_then(Value::as_str)
                else {
                    continue;
                };
                documents.insert(uri.to_string(), text.to_string());
                let analysis = analysis(uri, text);
                publish(&mut writer, uri, text, &analysis.diags).map_err(|_| 1)?;
            }
            "textDocument/didSave" => {
                let Some(uri) = params
                    .get("textDocument")
                    .and_then(|doc| doc.get("uri"))
                    .and_then(Value::as_str)
                else {
                    continue;
                };
                let text = params
                    .get("text")
                    .and_then(Value::as_str)
                    .map(str::to_string)
                    .or_else(|| documents.get(uri).cloned())
                    .unwrap_or_default();
                documents.insert(uri.to_string(), text.clone());
                let analysis = analysis(uri, &text);
                publish(&mut writer, uri, &text, &analysis.diags).map_err(|_| 1)?;
            }
            "textDocument/didClose" => {
                let Some(uri) = params
                    .get("textDocument")
                    .and_then(|doc| doc.get("uri"))
                    .and_then(Value::as_str)
                else {
                    continue;
                };
                documents.remove(uri);
                publish(&mut writer, uri, "", &[]).map_err(|_| 1)?;
            }
            "textDocument/hover" => {
                let result = hover(&params, &documents);
                reply(&mut writer, id, result);
            }
            "textDocument/completion" => {
                let result = completion(&params, &documents, variant);
                reply(&mut writer, id, result);
            }
            "textDocument/definition" => {
                let result = definition(&params, &documents);
                reply(&mut writer, id, result);
            }
            "textDocument/references" => {
                let result = references(&params, &documents);
                reply(&mut writer, id, result);
            }
            "textDocument/rename" => match rename(&params, &documents) {
                Ok(result) => reply(&mut writer, id, result),
                Err(message) => reply_error(&mut writer, id, -32602, &message),
            },
            "textDocument/formatting" => {
                let result = formatting(&params, &documents, variant);
                reply(&mut writer, id, result);
            }
            _ => {
                if id.is_some() {
                    reply_error(&mut writer, id, -32601, "method not found");
                }
            }
        }
    }

    Ok(())
}

fn read_message(reader: &mut impl BufRead) -> Result<Option<String>, u8> {
    let mut length = None;
    loop {
        let mut line = String::new();
        let read = reader.read_line(&mut line).map_err(|_| 1u8)?;
        if read == 0 {
            return Ok(None);
        }
        let line = line.trim_end_matches(['\r', '\n']);
        if line.is_empty() {
            break;
        }
        if let Some(value) = line.strip_prefix("Content-Length:") {
            length = value.trim().parse::<usize>().ok();
        }
    }
    let Some(length) = length else {
        return Err(1);
    };
    let mut body = vec![0; length];
    reader.read_exact(&mut body).map_err(|_| 1u8)?;
    Ok(Some(String::from_utf8_lossy(&body).into_owned()))
}

fn send(writer: &mut impl Write, message: &Value) -> io::Result<()> {
    let body = json::to_string(message);
    write!(writer, "Content-Length: {}\r\n\r\n{}", body.len(), body)?;
    writer.flush()
}

fn reply(writer: &mut impl Write, id: Option<Value>, result: Value) {
    let message = json::obj(vec![
        ("jsonrpc", json::str("2.0")),
        ("id", id.unwrap_or(Value::Null)),
        ("result", result),
    ]);
    let _ = send(writer, &message);
}

fn reply_error(writer: &mut impl Write, id: Option<Value>, code: i64, message: &str) {
    let body = json::obj(vec![
        ("jsonrpc", json::str("2.0")),
        ("id", id.unwrap_or(Value::Null)),
        (
            "error",
            json::obj(vec![
                ("code", json::int(code)),
                ("message", json::str(message)),
            ]),
        ),
    ]);
    let _ = send(writer, &body);
}

fn notify(writer: &mut impl Write, method: &str, params: Value) {
    let message = json::obj(vec![
        ("jsonrpc", json::str("2.0")),
        ("method", json::str(method)),
        ("params", params),
    ]);
    let _ = send(writer, &message);
}

fn publish(
    writer: &mut impl Write,
    uri: &str,
    text: &str,
    diags: &[Diag],
) -> io::Result<()> {
    let path = uri_to_path(uri);
    let diagnostics: Vec<Value> = diags
        .iter()
        .filter(|diag| match (&diag.file, &path) {
            (None, _) => true,
            (Some(file), Some(path)) => same_file(file, path),
            (Some(_), None) => true,
        })
        .map(|diag| {
            let range = diag_range(text, diag);
            let mut message = diag.message.clone();
            if let Some(hint) = &diag.hint {
                message.push_str("\n\nhint: ");
                message.push_str(hint);
            }
            json::obj(vec![
                ("range", range),
                ("severity", json::int(1)),
                ("source", json::str("basan")),
                ("message", json::str(message)),
            ])
        })
        .collect();
    notify(
        writer,
        "textDocument/publishDiagnostics",
        json::obj(vec![
            ("uri", json::str(uri)),
            ("diagnostics", json::arr(diagnostics)),
        ]),
    );
    Ok(())
}

struct Analysis {
    diags: Vec<Diag>,
    module: Option<Module>,
    files: Vec<FileRange>,
}

fn analysis(uri: &str, text: &str) -> Analysis {
    if let Some(path) = uri_to_path(uri) {
        if path.exists() {
            return match basan_core::load::load_with_source(&path, text) {
                Ok(project) => {
                    let files = project.files.clone();
                    let require_main = !has_contracts(&project.module);
                    match basan_core::check::check_with_entry(project.module, require_main) {
                        Ok(checked) => {
                            let mut diags = verify_diags(&checked);
                            basan_core::load::remap(&mut diags, &files);
                            Analysis {
                                diags,
                                module: Some(checked.module),
                                files,
                            }
                        }
                        Err(mut diags) => {
                            basan_core::load::remap(&mut diags, &files);
                            Analysis {
                                diags,
                                module: None,
                                files,
                            }
                        }
                    }
                }
                Err(diags) => Analysis {
                    diags,
                    module: None,
                    files: Vec::new(),
                },
            };
        }
    }
    match basan_core::compile_source_for_verify(text) {
        Ok(compiled) => {
            let diags = verify_diags(&compiled.checked);
            Analysis {
                diags,
                module: Some(compiled.module),
                files: Vec::new(),
            }
        }
        Err(diags) => Analysis {
            diags,
            module: None,
            files: Vec::new(),
        },
    }
}

fn has_contracts(module: &Module) -> bool {
    module
        .fns
        .iter()
        .any(|f| !f.requires.is_empty() || !f.ensures.is_empty())
}

/// Run fast Tier-1 Z3 verification on contracted functions and turn any
/// falsified obligations into live LSP diagnostics with counterexamples.
fn verify_diags(checked: &basan_core::Checked) -> Vec<Diag> {
    if !has_contracts(&checked.module) {
        return Vec::new();
    }
    let report = basan_core::smt::verify_module(checked, false);
    let mut diags = Vec::new();
    for f in &report.functions {
        if f.status == basan_core::smt::VerifyStatus::Falsified {
            if let Some(ce) = &f.counterexample {
                let inputs: Vec<String> = ce
                    .inputs
                    .iter()
                    .map(|(k, v)| format!("{k} = {v}"))
                    .collect();
                let actual = ce
                    .actual_return
                    .as_deref()
                    .map(|r| format!(" -> returned {r}"))
                    .unwrap_or_default();
                let msg = format!(
                    "verification failed in `{}`: violated {} (counterexample: {}({}){})",
                    f.name,
                    ce.obligation,
                    f.name,
                    inputs.join(", "),
                    actual
                );
                diags.push(
                    Diag::new(basan_core::Span::new(ce.line, ce.col), msg).with_hint(
                        "strengthen `requires` or fix the function so the contract holds for all inputs",
                    ),
                );
            }
        }
    }
    diags
}

fn formatting(params: &Value, documents: &HashMap<String, String>, variant: &Variant) -> Value {
    let Some(uri) = params
        .get("textDocument")
        .and_then(|doc| doc.get("uri"))
        .and_then(Value::as_str)
    else {
        return Value::Null;
    };
    let Some(text) = documents.get(uri) else {
        return Value::Null;
    };
    let analysis = analysis(uri, text);
    let Some(formatted) = format_source(text, variant, analysis.module.as_ref()) else {
        return Value::Null;
    };
    if formatted == *text {
        return json::arr(Vec::new());
    }
    json::arr(vec![json::obj(vec![
        ("range", full_range(text)),
        ("newText", json::str(formatted)),
    ])])
}

fn format_source(text: &str, variant: &Variant, module: Option<&Module>) -> Option<String> {
    let parsed;
    let module = match module {
        Some(module) => module,
        None => {
            parsed = parse_module(text)?;
            &parsed
        }
    };
    let names = project_names(module);
    Some(render_src::render_source_with_names(module, variant, &names))
}

fn parse_module(text: &str) -> Option<Module> {
    let tokens = basan_core::lexer::lex(text).ok()?;
    basan_core::parser::parse(&tokens).ok()
}

fn project_names(module: &Module) -> HashSet<String> {
    module
        .fns
        .iter()
        .map(|f| f.name.clone())
        .chain(module.externs.iter().map(|e| e.name.clone()))
        .chain(
            module
                .structs
                .iter()
                .flat_map(|s| s.methods.iter().map(|m| m.name.clone())),
        )
        .chain(
            module
                .enums
                .iter()
                .flat_map(|e| e.methods.iter().map(|m| m.name.clone())),
        )
        .chain(
            module
                .traits
                .iter()
                .flat_map(|t| t.methods.iter().map(|m| m.name.clone())),
        )
        .chain(
            module
                .impls
                .iter()
                .flat_map(|i| i.methods.iter().map(|m| m.name.clone())),
        )
        .collect()
}

fn hover(params: &Value, documents: &HashMap<String, String>) -> Value {
    let Some(uri) = params
        .get("textDocument")
        .and_then(|doc| doc.get("uri"))
        .and_then(Value::as_str)
    else {
        return Value::Null;
    };
    let Some(text) = documents.get(uri) else {
        return Value::Null;
    };
    let Some(position) = params.get("position") else {
        return Value::Null;
    };
    let (Some(line), Some(character)) = (
        position.get("line").and_then(Value::as_i64),
        position.get("character").and_then(Value::as_i64),
    ) else {
        return Value::Null;
    };
    let Some(line_text) = text.split('\n').nth(line.max(0) as usize) else {
        return Value::Null;
    };
    let line_text = line_text.trim_end_matches('\r');
    let char_index = utf16_to_char_index(line_text, character.max(0) as usize);
    let Some((word, start, end)) = word_at(line_text, char_index) else {
        return Value::Null;
    };
    let mut module = analysis(uri, text).module;
    if module.is_none() {
        module = parse_module(text);
    }
    let Some(contents) = hover_text(&word, module.as_ref()) else {
        return Value::Null;
    };
    json::obj(vec![
        (
            "contents",
            json::obj(vec![
                ("kind", json::str("markdown")),
                ("value", json::str(contents)),
            ]),
        ),
        (
            "range",
            range(
                line,
                char_to_utf16(line_text, start) as i64,
                line,
                char_to_utf16(line_text, end) as i64,
            ),
        ),
    ])
}

const BUILTIN_NAMES: &[&str] = &[
    "push",
    "len",
    "char_at",
    "range",
    "to_string",
    "split",
    "join",
    "trim",
    "contains",
    "starts_with",
    "ends_with",
    "to_int",
    "to_float",
    "str_reverse",
    "replace",
    "upper",
    "lower",
    "abs",
    "min",
    "max",
    "get",
    "set",
    "has",
    "delete",
    "keys",
    "values",
    "ok",
    "err",
    "is_ok",
    "is_err",
    "unwrap",
    "unwrap_or",
    "error",
    "args",
    "read_file",
    "write_file",
    "append_file",
    "file_exists",
    "read_line",
    "read_all",
    "env",
    "exit",
    "eprint",
    "map",
    "filter",
    "reduce",
    "assert",
    "assert_eq",
    "sort",
    "sort_by",
    "find",
    "index_of",
    "lines",
    "repeat",
    "sum",
    "reverse",
    "json_parse",
    "json_stringify",
    "json_pretty",
    "json_type",
    "json_get",
    "json_at",
    "json_len",
    "json_has",
    "json_keys",
    "json_path",
    "json_path_has",
    "json_path_set",
    "json_as_int",
    "json_as_float",
    "json_as_str",
    "json_as_bool",
    "json_null",
    "json_bool",
    "json_int",
    "json_float",
    "json_str",
    "json_array",
    "json_object",
    "now",
    "now_ms",
    "sleep",
    "iso_time",
    "iso_date",
    "clock_time",
    "timezone_offset",
    "local_time",
    "local_date",
    "local_clock",
    "unix_time",
];

fn completion(params: &Value, documents: &HashMap<String, String>, variant: &Variant) -> Value {
    let Some(uri) = params
        .get("textDocument")
        .and_then(|doc| doc.get("uri"))
        .and_then(Value::as_str)
    else {
        return json::arr(Vec::new());
    };
    let Some(text) = documents.get(uri) else {
        return json::arr(Vec::new());
    };
    let mut module = analysis(uri, text).module;
    if module.is_none() {
        module = parse_module(text);
    }
    let mut items = Vec::new();
    let mut seen = HashSet::new();

    if let Some(module) = &module {
        for f in &module.fns {
            push_completion(
                &mut items,
                &mut seen,
                &f.name,
                3,
                fn_signature(f),
                &f.name,
            );
        }
        for s in &module.structs {
            push_completion(
                &mut items,
                &mut seen,
                &s.name,
                22,
                format!("struct {}", s.name),
                &s.name,
            );
            for field in &s.fields {
                push_completion(
                    &mut items,
                    &mut seen,
                    &field.name,
                    5,
                    format!("{}: {}", field.name, field.ty),
                    &field.name,
                );
            }
            for method in &s.methods {
                push_completion(
                    &mut items,
                    &mut seen,
                    &method.name,
                    2,
                    fn_signature(method),
                    &method.name,
                );
            }
        }
        for e in &module.enums {
            push_completion(
                &mut items,
                &mut seen,
                &e.name,
                13,
                format!("enum {}", e.name),
                &e.name,
            );
            for variant in &e.variants {
                let detail = if variant.payload.is_empty() {
                    variant.name.clone()
                } else {
                    format!(
                        "{}({})",
                        variant.name,
                        variant
                            .payload
                            .iter()
                            .map(|ty| ty.to_string())
                            .collect::<Vec<_>>()
                            .join(", ")
                    )
                };
                push_completion(
                    &mut items,
                    &mut seen,
                    &variant.name,
                    20,
                    detail,
                    &variant.name,
                );
            }
            for method in &e.methods {
                push_completion(
                    &mut items,
                    &mut seen,
                    &method.name,
                    2,
                    fn_signature(method),
                    &method.name,
                );
            }
        }
        for t in &module.traits {
            push_completion(
                &mut items,
                &mut seen,
                &t.name,
                8,
                format!("trait {}", t.name),
                &t.name,
            );
            for method in &t.methods {
                push_completion(
                    &mut items,
                    &mut seen,
                    &method.name,
                    2,
                    fn_signature(method),
                    &method.name,
                );
            }
        }
        for imp in &module.impls {
            for method in &imp.methods {
                push_completion(
                    &mut items,
                    &mut seen,
                    &method.name,
                    2,
                    fn_signature(method),
                    &method.name,
                );
            }
        }
    }

    for canonical in BUILTIN_NAMES {
        let label = lang::builtin_spell(variant, canonical);
        push_completion(
            &mut items,
            &mut seen,
            &label,
            3,
            "builtin function",
            &label,
        );
    }
    for (_, spelling) in variant.keywords {
        push_completion(
            &mut items,
            &mut seen,
            spelling,
            14,
            "keyword",
            spelling,
        );
    }
    for name in ["int", "float", "bool", "string", "Json", "Result"] {
        push_completion(&mut items, &mut seen, name, 25, "type", name);
    }

    json::arr(items)
}

fn push_completion(
    items: &mut Vec<Value>,
    seen: &mut HashSet<String>,
    label: &str,
    kind: i64,
    detail: impl Into<String>,
    insert: &str,
) {
    if !seen.insert(label.to_string()) {
        return;
    }
    items.push(json::obj(vec![
        ("label", json::str(label)),
        ("kind", json::int(kind)),
        ("detail", json::str(detail)),
        ("insertText", json::str(insert)),
    ]));
}

fn definition(params: &Value, documents: &HashMap<String, String>) -> Value {
    let Some(uri) = params
        .get("textDocument")
        .and_then(|doc| doc.get("uri"))
        .and_then(Value::as_str)
    else {
        return Value::Null;
    };
    let Some(text) = documents.get(uri) else {
        return Value::Null;
    };
    let Some(position) = params.get("position") else {
        return Value::Null;
    };
    let (Some(line), Some(character)) = (
        position.get("line").and_then(Value::as_i64),
        position.get("character").and_then(Value::as_i64),
    ) else {
        return Value::Null;
    };
    let Some(line_text) = text.split('\n').nth(line.max(0) as usize) else {
        return Value::Null;
    };
    let line_text = line_text.trim_end_matches('\r');
    let char_index = utf16_to_char_index(line_text, character.max(0) as usize);
    let Some((word, _, _)) = word_at(line_text, char_index) else {
        return Value::Null;
    };
    let analysis = analysis(uri, text);
    let parsed;
    let module = match &analysis.module {
        Some(module) => module,
        None => match parse_module(text) {
            Some(module) => {
                parsed = module;
                &parsed
            }
            None => return Value::Null,
        },
    };
    let Some(span) = declaration_span(module, &word) else {
        return Value::Null;
    };
    let Some(location) = declaration_location(
        &analysis,
        uri,
        text,
        span,
        word.chars().count(),
    ) else {
        return Value::Null;
    };
    json::arr(vec![location])
}

fn declaration_span(module: &Module, word: &str) -> Option<Span> {
    if let Some(f) = module.fns.iter().find(|f| f.name == word) {
        return Some(f.span);
    }
    if let Some(s) = module.structs.iter().find(|s| s.name == word) {
        return Some(s.span);
    }
    if let Some(e) = module.enums.iter().find(|e| e.name == word) {
        return Some(e.span);
    }
    if let Some(t) = module.traits.iter().find(|t| t.name == word) {
        return Some(t.span);
    }
    if let Some(f) = module
        .structs
        .iter()
        .flat_map(|s| s.methods.iter())
        .chain(module.enums.iter().flat_map(|e| e.methods.iter()))
        .chain(module.impls.iter().flat_map(|i| i.methods.iter()))
        .find(|f| f.name == word)
    {
        return Some(f.span);
    }
    if let Some(field) = module
        .structs
        .iter()
        .flat_map(|s| s.fields.iter())
        .find(|f| f.name == word)
    {
        return Some(field.span);
    }
    module
        .enums
        .iter()
        .flat_map(|e| e.variants.iter())
        .find(|v| v.name == word)
        .map(|v| v.span)
}

fn declaration_location(
    analysis: &Analysis,
    active_uri: &str,
    active_text: &str,
    span: Span,
    name_chars: usize,
) -> Option<Value> {
    let active_path = uri_to_path(active_uri);
    let (target_uri, target_path, local_line) = if let Some(file) = analysis
        .files
        .iter()
        .find(|file| span.line >= file.start && span.line <= file.end)
    {
        let uri = match &active_path {
            Some(path) if same_file(&file.path.display().to_string(), path) => {
                active_uri.to_string()
            }
            _ => path_to_uri(&file.path),
        };
        (uri, Some(file.path.clone()), span.line - file.start + 1)
    } else if analysis.files.is_empty() {
        (
            active_uri.to_string(),
            active_path.clone(),
            span.line,
        )
    } else {
        return None;
    };
    let target_text = match (&target_path, &active_path) {
        (Some(path), Some(active)) if same_file(&path.display().to_string(), active) => {
            active_text.to_string()
        }
        (Some(path), _) => fs::read_to_string(path).ok()?,
        _ => active_text.to_string(),
    };
    let line_text = target_text
        .split('\n')
        .nth(local_line.saturating_sub(1) as usize)
        .unwrap_or("")
        .trim_end_matches('\r');
    let one_based_col = span.col.saturating_sub(1) as usize;
    let start = one_based_col.min(line_text.chars().count());
    let end = (start + name_chars).min(line_text.chars().count());
    Some(json::obj(vec![
        ("uri", json::str(target_uri)),
        (
            "range",
            range(
                local_line.saturating_sub(1) as i64,
                char_to_utf16(line_text, start) as i64,
                local_line.saturating_sub(1) as i64,
                char_to_utf16(line_text, end) as i64,
            ),
        ),
    ]))
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Occurrence {
    uri: String,
    /// Zero-based line.
    line: u32,
    /// One-based source column, used to match declaration spans.
    col: u32,
    /// UTF-16 range on the line.
    start: u32,
    end: u32,
}

fn references(params: &Value, documents: &HashMap<String, String>) -> Value {
    let Some((uri, text, line, character)) = position_params(params, documents) else {
        return Value::Null;
    };
    let Some(line_text) = text.split('\n').nth(line as usize) else {
        return Value::Null;
    };
    let line_text = line_text.trim_end_matches('\r');
    let char_index = utf16_to_char_index(line_text, character as usize);
    let Some((word, _, _)) = word_at(line_text, char_index) else {
        return Value::Null;
    };
    if is_reserved_name(&word) {
        return Value::Null;
    }
    let analysis = analysis(uri, text);
    let include_declaration = params
        .get("context")
        .and_then(|context| context.get("includeDeclaration"))
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let mut occurrences = occurrences(&analysis, uri, text, &word);
    if !include_declaration {
        let declarations = declaration_positions(&analysis, uri, text, &word);
        occurrences.retain(|occurrence| {
            !declarations.contains(&(occurrence.uri.clone(), occurrence.line + 1, occurrence.col))
        });
    }
    json::arr(
        occurrences
            .iter()
            .map(|occurrence| {
                json::obj(vec![
                    ("uri", json::str(occurrence.uri.clone())),
                    (
                        "range",
                        range(
                            occurrence.line as i64,
                            occurrence.start as i64,
                            occurrence.line as i64,
                            occurrence.end as i64,
                        ),
                    ),
                ])
            })
            .collect(),
    )
}

fn rename(params: &Value, documents: &HashMap<String, String>) -> Result<Value, String> {
    let Some((uri, text, line, character)) = position_params(params, documents) else {
        return Err("rename needs a text document position".to_string());
    };
    let Some(new_name) = params.get("newName").and_then(Value::as_str) else {
        return Err("rename needs a new name".to_string());
    };
    if !valid_identifier(new_name) {
        return Err(format!("`{new_name}` is not a valid Basan identifier"));
    }
    let Some(line_text) = text.split('\n').nth(line as usize) else {
        return Err("position is outside the document".to_string());
    };
    let line_text = line_text.trim_end_matches('\r');
    let char_index = utf16_to_char_index(line_text, character as usize);
    let Some((word, _, _)) = word_at(line_text, char_index) else {
        return Err("there is no identifier at the cursor".to_string());
    };
    if is_reserved_name(&word) {
        return Err(format!("cannot rename `{word}`"));
    }
    let analysis = analysis(uri, text);
    let occurrences = occurrences(&analysis, uri, text, &word);
    if occurrences.is_empty() {
        return Err(format!("no occurrences of `{word}`"));
    }
    let mut changes: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    for occurrence in occurrences {
        changes
            .entry(occurrence.uri)
            .or_default()
            .push(json::obj(vec![
                (
                    "range",
                    range(
                        occurrence.line as i64,
                        occurrence.start as i64,
                        occurrence.line as i64,
                        occurrence.end as i64,
                    ),
                ),
                ("newText", json::str(new_name)),
            ]));
    }
    let changes = changes
        .into_iter()
        .map(|(uri, edits)| (uri, json::arr(edits)))
        .collect();
    Ok(json::obj(vec![("changes", json::obj_owned(changes))]))
}

fn position_params<'a>(
    params: &'a Value,
    documents: &'a HashMap<String, String>,
) -> Option<(&'a str, &'a str, u32, u32)> {
    let uri = params
        .get("textDocument")
        .and_then(|doc| doc.get("uri"))
        .and_then(Value::as_str)?;
    let text = documents.get(uri)?;
    let position = params.get("position")?;
    let line = position.get("line").and_then(Value::as_i64)?;
    let character = position.get("character").and_then(Value::as_i64)?;
    Some((uri, text, line.max(0) as u32, character.max(0) as u32))
}

fn occurrences(
    analysis: &Analysis,
    active_uri: &str,
    active_text: &str,
    word: &str,
) -> Vec<Occurrence> {
    let active_path = uri_to_path(active_uri);
    let mut out = Vec::new();
    if analysis.files.is_empty() {
        scan_occurrences(active_uri, active_text, word, &mut out);
    } else {
        for file in &analysis.files {
            let uri = match &active_path {
                Some(path) if same_file(&file.path.display().to_string(), path) => {
                    active_uri.to_string()
                }
                _ => path_to_uri(&file.path),
            };
            let source = match &active_path {
                Some(path) if same_file(&file.path.display().to_string(), path) => {
                    active_text.to_string()
                }
                _ => match fs::read_to_string(&file.path) {
                    Ok(source) => source,
                    Err(_) => continue,
                },
            };
            scan_occurrences(&uri, &source, word, &mut out);
        }
    }
    out.sort_by(|a, b| {
        (&a.uri, a.line, a.start)
            .cmp(&(&b.uri, b.line, b.start))
    });
    out.dedup();
    out
}

fn scan_occurrences(uri: &str, source: &str, word: &str, out: &mut Vec<Occurrence>) {
    let Ok(tokens) = basan_core::lexer::lex(source) else {
        return;
    };
    let line_start = 0;
    let lines: Vec<&str> = source.split('\n').collect();
    for token in tokens {
        let Tok::Ident(name) = &token.tok else {
            continue;
        };
        if name != word {
            continue;
        }
        let line = token.span.line.saturating_sub(1) + line_start;
        let Some(line_text) = lines.get(line as usize) else {
            continue;
        };
        let line_text = line_text.trim_end_matches('\r');
        let char_len = line_text.chars().count();
        let start_char = (token.span.col.saturating_sub(1) as usize).min(char_len);
        let end_char = (start_char + word.chars().count()).min(char_len);
        out.push(Occurrence {
            uri: uri.to_string(),
            line,
            col: token.span.col,
            start: char_to_utf16(line_text, start_char),
            end: char_to_utf16(line_text, end_char),
        });
    }
}

fn declaration_positions(
    analysis: &Analysis,
    active_uri: &str,
    active_text: &str,
    word: &str,
) -> HashSet<(String, u32, u32)> {
    let parsed;
    let module = match &analysis.module {
        Some(module) => module,
        None => {
            let Some(module) = parse_module(active_text) else {
                return HashSet::new();
            };
            parsed = module;
            &parsed
        }
    };
    let mut positions = HashSet::new();
    for span in declaration_spans(module, word) {
        if let Some(position) = local_position(analysis, active_uri, span) {
            positions.insert(position);
        }
    }
    positions
}

fn local_position(
    analysis: &Analysis,
    active_uri: &str,
    span: Span,
) -> Option<(String, u32, u32)> {
    if let Some(file) = analysis
        .files
        .iter()
        .find(|file| span.line >= file.start && span.line <= file.end)
    {
        let uri = match uri_to_path(active_uri) {
            Some(path) if same_file(&file.path.display().to_string(), &path) => {
                active_uri.to_string()
            }
            _ => path_to_uri(&file.path),
        };
        return Some((uri, span.line - file.start + 1, span.col));
    }
    if analysis.files.is_empty() {
        return Some((active_uri.to_string(), span.line, span.col));
    }
    None
}

fn declaration_spans(module: &Module, word: &str) -> Vec<Span> {
    let mut spans = Vec::new();
    for f in &module.fns {
        if f.name == word {
            spans.push(f.span);
        }
    }
    for s in &module.structs {
        if s.name == word {
            spans.push(s.span);
        }
        for field in &s.fields {
            if field.name == word {
                spans.push(field.span);
            }
        }
        for method in &s.methods {
            if method.name == word {
                spans.push(method.span);
            }
        }
    }
    for e in &module.enums {
        if e.name == word {
            spans.push(e.span);
        }
        for variant in &e.variants {
            if variant.name == word {
                spans.push(variant.span);
            }
        }
        for method in &e.methods {
            if method.name == word {
                spans.push(method.span);
            }
        }
    }
    for t in &module.traits {
        if t.name == word {
            spans.push(t.span);
        }
        for method in &t.methods {
            if method.name == word {
                spans.push(method.span);
            }
        }
    }
    for imp in &module.impls {
        for method in &imp.methods {
            if method.name == word {
                spans.push(method.span);
            }
        }
    }
    spans
}

fn is_reserved_name(word: &str) -> bool {
    lang::lookup(word).is_some()
        || lang::canonical_builtin(word).is_some()
        || matches!(word, "Json" | "Result" | "self")
}

fn valid_identifier(name: &str) -> bool {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first.is_alphabetic() || first == '_')
        && chars.all(|c| c.is_alphanumeric() || c == '_')
        && !is_reserved_name(name)
}

fn path_to_uri(path: &Path) -> String {
    let text = path
        .canonicalize()
        .unwrap_or_else(|_| path.to_path_buf())
        .display()
        .to_string();
    let text = text.strip_prefix(r"\\?\").unwrap_or(&text);
    let mut normalized = text.replace('\\', "/");
    if cfg!(windows) && !normalized.starts_with('/') {
        normalized.insert(0, '/');
    }
    let mut encoded = String::from("file://");
    encoded.push_str(&percent_encode_path(&normalized));
    encoded
}

fn percent_encode_path(text: &str) -> String {
    let mut out = String::new();
    for byte in text.as_bytes() {
        if byte.is_ascii_alphanumeric()
            || matches!(*byte, b'-' | b'_' | b'.' | b'~' | b'/' | b':')
        {
            out.push(*byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

fn hover_text(word: &str, module: Option<&Module>) -> Option<String> {
    if let Some(module) = module {
        if let Some(f) = module.fns.iter().find(|f| f.name == word) {
            return Some(format!("```basan\n{}\n```", fn_signature(f)));
        }
        if let Some(f) = module
            .structs
            .iter()
            .flat_map(|s| s.methods.iter())
            .chain(module.enums.iter().flat_map(|e| e.methods.iter()))
            .chain(module.impls.iter().flat_map(|i| i.methods.iter()))
            .find(|f| f.name == word)
        {
            return Some(format!("```basan\n{}\n```", fn_signature(f)));
        }
        if let Some(s) = module.structs.iter().find(|s| s.name == word) {
            let fields: Vec<String> = s
                .fields
                .iter()
                .map(|f| format!("{}: {}", f.name, f.ty))
                .collect();
            let params = if s.type_params.is_empty() {
                String::new()
            } else {
                format!("<{}>", s.type_params.join(", "))
            };
            return Some(format!(
                "```basan\nstruct {}{} {{ {} }}\n```",
                s.name,
                params,
                fields.join(", ")
            ));
        }
        if let Some(e) = module.enums.iter().find(|e| e.name == word) {
            let variants: Vec<String> = e
                .variants
                .iter()
                .map(|v| {
                    if v.payload.is_empty() {
                        v.name.clone()
                    } else {
                        format!(
                            "{}({})",
                            v.name,
                            v.payload
                                .iter()
                                .map(|ty| ty.to_string())
                                .collect::<Vec<_>>()
                                .join(", ")
                        )
                    }
                })
                .collect();
            let params = if e.type_params.is_empty() {
                String::new()
            } else {
                format!("<{}>", e.type_params.join(", "))
            };
            return Some(format!(
                "```basan\nenum {}{} {{ {} }}\n```",
                e.name,
                params,
                variants.join(", ")
            ));
        }
        if let Some(t) = module.traits.iter().find(|t| t.name == word) {
            return Some(format!("```basan\ntrait {} {{ ... }}\n```", t.name));
        }
    }
    if let Some(canonical) = lang::canonical_builtin(word) {
        return Some(builtin_hover(canonical));
    }
    if let Some(keyword) = lang::lookup(word) {
        return Some(keyword_hover(keyword));
    }
    None
}

fn fn_signature(f: &FnDecl) -> String {
    let params: Vec<String> = f
        .params
        .iter()
        .map(|p| {
            if p.name == "self" {
                "self".to_string()
            } else {
                format!("{}: {}", p.name, p.ty)
            }
        })
        .collect();
    let ret = if f.ret.is_unit() {
        String::new()
    } else {
        format!(" -> {}", f.ret)
    };
    let mut sig = format!("fn {}({}){}", f.name, params.join(", "), ret);
    for req in &f.requires {
        sig.push_str(&format!("\n  requires {}", render_src::render_expr_en(req)));
    }
    for ens in &f.ensures {
        sig.push_str(&format!("\n  ensures {}", render_src::render_expr_en(ens)));
    }
    sig
}

fn keyword_hover(keyword: Keyword) -> String {
    let text = match keyword {
        Keyword::Fn => "`fn` — define a function",
        Keyword::Let => "`let` — declare or assign a local",
        Keyword::If => "`if` — conditional branch",
        Keyword::Else => "`else` — alternate branch",
        Keyword::While => "`while` — loop while a condition is true",
        Keyword::For => "`for ... in ...` — iterate a list, map or range",
        Keyword::In => "`in` — iterate over a value",
        Keyword::Return => "`return` — leave the function with a value",
        Keyword::Break => "`break` — leave the nearest loop",
        Keyword::Continue => "`continue` — next loop iteration",
        Keyword::True => "`true` — boolean true",
        Keyword::False => "`false` — boolean false",
        Keyword::Print => "`print` — write a line to stdout",
        Keyword::Struct => "`struct` — declare a product type",
        Keyword::Enum => "`enum` — declare a tagged union",
        Keyword::Trait => "`trait` — declare method signatures",
        Keyword::Impl => "`impl` — implement a trait",
        Keyword::Import => "`import \"file.xn\"` — include another file",
        Keyword::Extern => "`extern fn` — declare a function from rust/shim.rs",
        Keyword::Match => "`match` — branch on enum variants",
        Keyword::TypeInt => "`int` — 64-bit signed integer",
        Keyword::TypeBool => "`bool` — boolean",
        Keyword::TypeString => "`string` — UTF-8 string",
        Keyword::TypeFloat => "`float` — 64-bit float",
        Keyword::Mut => "`mut` — mutable local (optional; locals are mutable)",
    };
    format!("**basan**\n\n{text}")
}

fn builtin_hover(canonical: &str) -> String {
    let signature = match canonical {
        "len" => "len(value) -> int",
        "push" => "push(xs, value)",
        "to_string" => "to_string(value) -> string",
        "char_at" => "char_at(s, i) -> string / char_at(xs) -> int",
        "range" => "range(n) -> [int]",
        "split" => "split(s, sep) -> [string]",
        "join" => "join(xs, sep) -> string",
        "trim" => "trim(s[, chars]) -> string",
        "contains" => "contains(s, part) -> bool",
        "starts_with" => "starts_with(s, prefix) -> bool",
        "ends_with" => "ends_with(s, suffix) -> bool",
        "to_int" => "to_int(value) -> int",
        "to_float" => "to_float(value) -> float",
        "str_reverse" => "str_reverse(s) -> string",
        "replace" => "replace(s, from, to) -> string",
        "upper" => "upper(s) -> string",
        "lower" => "lower(s) -> string",
        "abs" => "abs(n) -> number",
        "min" => "min(a, b) -> number",
        "max" => "max(a, b) -> number",
        "get" => "get(map, key[, default]) -> value",
        "set" => "set(map, key, value)",
        "has" => "has(map, key) -> bool",
        "delete" => "delete(map, key)",
        "keys" => "keys(map) -> [key]",
        "values" => "values(map) -> [value]",
        "ok" => "ok(value) -> Result[value]",
        "err" => "err(message) -> Result[value]",
        "is_ok" => "is_ok(result) -> bool",
        "is_err" => "is_err(result) -> bool",
        "unwrap" => "unwrap(result) -> value",
        "unwrap_or" => "unwrap_or(result, default) -> value",
        "error" => "error(result) -> string",
        "args" => "args() -> [string]",
        "read_file" => "read_file(path) -> Result[string]",
        "write_file" => "write_file(path, text) -> Result[unit]",
        "append_file" => "append_file(path, text) -> Result[unit]",
        "file_exists" => "file_exists(path) -> bool",
        "read_line" => "read_line() -> Result[string]",
        "read_all" => "read_all() -> Result[string]",
        "env" => "env(name[, default]) -> Result[string] / string",
        "exit" => "exit(code)",
        "eprint" => "eprint(value)",
        "map" => "map(xs, fn(x) { ... }) -> [value]",
        "filter" => "filter(xs, fn(x) { ... }) -> [value]",
        "reduce" => "reduce(xs, initial, fn(acc, x) { ... }) -> value",
        "assert" => "assert(condition)",
        "assert_eq" => "assert_eq(a, b)",
        "sort" => "sort(xs) -> [value]",
        "sort_by" => "sort_by(xs, fn(a, b) { a < b }) -> [value]",
        "find" => "find(xs, fn(x) { ... }) -> int",
        "index_of" => "index_of(xs, value) -> int",
        "lines" => "lines(s) -> [string]",
        "repeat" => "repeat(s, n) -> string",
        "sum" => "sum(xs) -> number",
        "reverse" => "reverse(xs) -> [value]",
        "json_parse" => "json_parse(s) -> Result[Json]",
        "json_stringify" => "json_stringify(value) -> string",
        "json_pretty" => "json_pretty(value) -> string",
        "json_type" => "json_type(value) -> string",
        "json_get" => "json_get(value, key) -> Json",
        "json_at" => "json_at(value, index) -> Json",
        "json_len" => "json_len(value) -> int",
        "json_has" => "json_has(value, key) -> bool",
        "json_keys" => "json_keys(value) -> [string]",
        "json_path" => "json_path(value, path) -> Json",
        "json_path_has" => "json_path_has(value, path) -> bool",
        "json_path_set" => "json_path_set(value, path, new_value) -> Json",
        "json_as_int" => "json_as_int(value) -> int",
        "json_as_float" => "json_as_float(value) -> float",
        "json_as_str" => "json_as_str(value) -> string",
        "json_as_bool" => "json_as_bool(value) -> bool",
        "json_null" => "json_null() -> Json",
        "json_bool" => "json_bool(value) -> Json",
        "json_int" => "json_int(value) -> Json",
        "json_float" => "json_float(value) -> Json",
        "json_str" => "json_str(value) -> Json",
        "json_array" => "json_array(values) -> Json",
        "json_object" => "json_object(fields) -> Json",
        "now" => "now() -> int (Unix seconds)",
        "now_ms" => "now_ms() -> int (Unix milliseconds)",
        "sleep" => "sleep(milliseconds)",
        "iso_time" => "iso_time(timestamp[, offset_minutes]) -> string",
        "iso_date" => "iso_date(timestamp[, offset_minutes]) -> string",
        "clock_time" => "clock_time(timestamp[, offset_minutes]) -> string",
        "timezone_offset" => "timezone_offset() -> int (BASAN_TZ_OFFSET minutes)",
        "local_time" => "local_time(timestamp) -> string",
        "local_date" => "local_date(timestamp) -> string",
        "local_clock" => "local_clock(timestamp) -> string",
        "unix_time" => "unix_time(year, month, day, hour, minute, second, offset_minutes) -> int",
        _ => return format!("**basan builtin** `{canonical}`"),
    };
    format!("**basan builtin**\n\n```basan\n{signature}\n```")
}

fn diag_range(text: &str, diag: &Diag) -> Value {
    let line = diag.span.line.saturating_sub(1) as usize;
    let line_text = text.split('\n').nth(line).unwrap_or("").trim_end_matches('\r');
    let line_len = line_text.chars().count();
    let start = char_to_utf16(
        line_text,
        line_len.min(diag.span.col.saturating_sub(1) as usize),
    );
    let end = (start + 1).min(line_text.chars().map(char::len_utf16).sum::<usize>() as u32);
    range(line as i64, start as i64, line as i64, end as i64)
}

fn range(start_line: i64, start_character: i64, end_line: i64, end_character: i64) -> Value {
    json::obj(vec![
        (
            "start",
            json::obj(vec![
                ("line", json::int(start_line)),
                ("character", json::int(start_character)),
            ]),
        ),
        (
            "end",
            json::obj(vec![
                ("line", json::int(end_line)),
                ("character", json::int(end_character)),
            ]),
        ),
    ])
}

fn full_range(text: &str) -> Value {
    let mut line = 0i64;
    let mut last = "";
    for part in text.split('\n') {
        line += 1;
        last = part.trim_end_matches('\r');
    }
    range(0, 0, line - 1, char_to_utf16(last, last.chars().count()) as i64)
}

fn word_at(line: &str, char_index: usize) -> Option<(String, usize, usize)> {
    let chars: Vec<char> = line.chars().collect();
    if chars.is_empty() {
        return None;
    }
    let mut index = char_index.min(chars.len() - 1);
    if !is_word_char(chars[index]) && index > 0 && is_word_char(chars[index - 1]) {
        index -= 1;
    }
    if !is_word_char(chars[index]) {
        return None;
    }
    let mut start = index;
    while start > 0 && is_word_char(chars[start - 1]) {
        start -= 1;
    }
    let mut end = index + 1;
    while end < chars.len() && is_word_char(chars[end]) {
        end += 1;
    }
    Some((chars[start..end].iter().collect(), start, end))
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn utf16_to_char_index(line: &str, character: usize) -> usize {
    let mut units = 0;
    for (index, c) in line.chars().enumerate() {
        if units >= character {
            return index;
        }
        units += c.len_utf16();
    }
    line.chars().count()
}

fn char_to_utf16(line: &str, char_index: usize) -> u32 {
    line.chars()
        .take(char_index)
        .map(char::len_utf16)
        .sum::<usize>() as u32
}

fn uri_to_path(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file://")?;
    let mut path = percent_decode(rest);
    if cfg!(windows) {
        if path.starts_with('/') && path.chars().nth(2) == Some(':') {
            path.remove(0);
        }
        path = path.replace('/', "\\");
    }
    Some(PathBuf::from(path))
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(high), Some(low)) = (hex(bytes[i + 1]), hex(bytes[i + 2])) {
                out.push(high * 16 + low);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn same_file(file: &str, path: &Path) -> bool {
    let file = Path::new(file);
    if file == path {
        return true;
    }
    match (file.canonicalize(), path.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_words_and_utf16_offsets() {
        assert_eq!(word_at("let name = 1", 5), Some(("name".to_string(), 4, 8)));
        assert_eq!(utf16_to_char_index("a😀b", 3), 2);
        assert_eq!(char_to_utf16("a😀b", 2), 3);
        assert_eq!(
            word_at("print(名字)", 7),
            Some(("名字".to_string(), 6, 8))
        );
    }

    #[test]
    fn formats_a_source_string() {
        let variant = lang::variant("en").unwrap();
        let formatted = format_source("fn main(){print(1)}", variant, None).unwrap();
        assert!(formatted.contains("fn main()"), "{formatted}");
        assert!(formatted.contains("print(1)"), "{formatted}");
    }

    #[test]
    fn rename_requires_a_fresh_identifier() {
        assert!(valid_identifier("sum2"));
        assert!(valid_identifier("名字"));
        assert!(!valid_identifier("2sum"));
        assert!(!valid_identifier("two words"));
        assert!(!valid_identifier("fn"));
        assert!(!valid_identifier("json_parse"));
        assert!(!valid_identifier("self"));
        assert!(!valid_identifier("Result"));
    }

    #[test]
    fn occurrences_skip_strings_and_comments() {
        let mut out = Vec::new();
        scan_occurrences(
            "file:///tmp/x.xn",
            "fn add(a: int) { a }\n// add is mentioned\nprint(\"add\")\nadd(1)\n",
            "add",
            &mut out,
        );
        assert_eq!(out.len(), 2, "{out:?}");
    }
}
