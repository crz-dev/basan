use std::io::Write;
use std::process::{Command, Stdio};

fn frame(body: &str) -> Vec<u8> {
    format!("Content-Length: {}\r\n\r\n{}", body.len(), body).into_bytes()
}

fn file_uri(path: &std::path::Path) -> String {
    let text = path.display().to_string().replace('\\', "/");
    if text.starts_with('/') {
        format!("file://{text}")
    } else {
        format!("file:///{text}")
    }
}

#[test]
fn language_server_initializes_hovers_formats_and_reports_errors() {
    let exe = env!("CARGO_BIN_EXE_basan");
    let mut child = Command::new(exe)
        .arg("lsp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let uri = "file:///tmp/basan-lsp-test.xn";
    let messages = [
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#,
        r#"{"jsonrpc":"2.0","method":"initialized","params":{}}"#,
        r#"{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":"file:///tmp/basan-lsp-test.xn","languageId":"xuan","version":1,"text":"fn main() { print(1) }\n"}}}"#,
        r#"{"jsonrpc":"2.0","id":2,"method":"textDocument/hover","params":{"textDocument":{"uri":"file:///tmp/basan-lsp-test.xn"},"position":{"line":0,"character":3}}}"#,
        r#"{"jsonrpc":"2.0","id":3,"method":"textDocument/formatting","params":{"textDocument":{"uri":"file:///tmp/basan-lsp-test.xn"},"options":{}}}"#,
        r#"{"jsonrpc":"2.0","id":4,"method":"textDocument/completion","params":{"textDocument":{"uri":"file:///tmp/basan-lsp-test.xn"},"position":{"line":0,"character":3}}}"#,
        r#"{"jsonrpc":"2.0","id":5,"method":"textDocument/definition","params":{"textDocument":{"uri":"file:///tmp/basan-lsp-test.xn"},"position":{"line":0,"character":3}}}"#,
        r#"{"jsonrpc":"2.0","method":"textDocument/didChange","params":{"textDocument":{"uri":"file:///tmp/basan-lsp-test.xn","version":2},"contentChanges":[{"text":"fn main() { print(missing()) }\n"}]}}"#,
        r#"{"jsonrpc":"2.0","id":6,"method":"shutdown","params":null}"#,
        r#"{"jsonrpc":"2.0","method":"exit","params":null}"#,
    ];
    for message in messages {
        stdin.write_all(&frame(message)).unwrap();
    }
    drop(stdin);

    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(text.contains("\"hoverProvider\":true"), "{text}");
    assert!(
        text.contains("\"documentFormattingProvider\":true"),
        "{text}"
    );
    assert!(text.contains("\"completionProvider\""), "{text}");
    assert!(text.contains("\"definitionProvider\":true"), "{text}");
    assert!(text.contains("textDocument/publishDiagnostics"), "{text}");
    assert!(text.contains("fn main()"), "{text}");
    assert!(text.contains("\"newText\""), "{text}");
    assert!(text.contains("\"label\":\"json_path\""), "{text}");
    assert!(text.contains("\"label\":\"main\""), "{text}");
    assert!(text.contains("\"id\":5"), "{text}");
    assert!(text.contains("unknown function"), "{text}");
    assert!(text.contains(&format!("\"uri\":\"{uri}\"")), "{text}");
    assert!(text.contains("\"id\":6"), "{text}");
}

#[test]
fn references_and_rename_cover_occurrences() {
    let exe = env!("CARGO_BIN_EXE_basan");
    let mut child = Command::new(exe)
        .arg("lsp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let uri = "file:///tmp/basan-lsp-rename.xn";
    let source = "fn add(a: int, b: int) -> int { a + b }\\n\\nfn main() { print(add(1, 2)); print(add(3, 4)) }\\n";
    let open = format!(
        r#"{{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{{"textDocument":{{"uri":"{uri}","languageId":"xuan","version":1,"text":"{source}"}}}}}}"#
    );
    let references = format!(
        r#"{{"jsonrpc":"2.0","id":2,"method":"textDocument/references","params":{{"textDocument":{{"uri":"{uri}"}},"position":{{"line":0,"character":4}},"context":{{"includeDeclaration":true}}}}}}"#
    );
    let rename = format!(
        r#"{{"jsonrpc":"2.0","id":3,"method":"textDocument/rename","params":{{"textDocument":{{"uri":"{uri}"}},"position":{{"line":0,"character":4}},"newName":"sum2"}}}}"#
    );
    let messages = [
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#.to_string(),
        open,
        references,
        rename,
        r#"{"jsonrpc":"2.0","id":4,"method":"shutdown","params":null}"#.to_string(),
        r#"{"jsonrpc":"2.0","method":"exit","params":null}"#.to_string(),
    ];
    for message in &messages {
        stdin.write_all(&frame(message)).unwrap();
    }
    drop(stdin);
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(text.contains("\"referencesProvider\":true"), "{text}");
    assert!(text.contains("\"renameProvider\":true"), "{text}");
    assert!(text.contains("\"changes\""), "{text}");
    assert!(text.contains("\"newText\":\"sum2\""), "{text}");
    assert!(text.contains("\"id\":2"), "{text}");
    assert!(text.contains("\"id\":3"), "{text}");
}

#[test]
fn definition_follows_imports() {
    let dir = std::env::temp_dir().join(format!("basan-lsp-import-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let lib = dir.join("lib.xn");
    let main = dir.join("main.xn");
    std::fs::write(&lib, "fn add(a: int, b: int) -> int { a + b }\n").unwrap();
    let main_source = "import \"lib.xn\"\n\nfn main() { print(add(1, 2)) }\n";
    std::fs::write(&main, main_source).unwrap();
    let main_uri = file_uri(&main);
    let lib_uri = file_uri(&lib);

    let exe = env!("CARGO_BIN_EXE_basan");
    let mut child = Command::new(exe)
        .arg("lsp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let open = format!(
        r#"{{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{{"textDocument":{{"uri":"{main_uri}","languageId":"xuan","version":1,"text":"import \"lib.xn\"\n\nfn main() {{ print(add(1, 2)) }}\n"}}}}}}"#
    );
    let definition = format!(
        r#"{{"jsonrpc":"2.0","id":2,"method":"textDocument/definition","params":{{"textDocument":{{"uri":"{main_uri}"}},"position":{{"line":2,"character":20}}}}}}"#
    );
    let messages = [
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#.to_string(),
        open,
        definition,
        r#"{"jsonrpc":"2.0","id":3,"method":"shutdown","params":null}"#.to_string(),
        r#"{"jsonrpc":"2.0","method":"exit","params":null}"#.to_string(),
    ];
    for message in &messages {
        stdin.write_all(&frame(message)).unwrap();
    }
    drop(stdin);
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(text.contains(&format!("\"uri\":\"{lib_uri}\"")), "{text}");
    assert!(text.contains("\"line\":0"), "{text}");
    let _ = std::fs::remove_dir_all(&dir);
}
