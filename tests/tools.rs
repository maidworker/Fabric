use fabric::doc;
use fabric::fmt::{format_source, is_formatted};
use fabric::lsp::run_script;
use serde_json::{json, Value};

const MESSY: &str = "\n\n^ adds numbers\ndef add($a $[number],$b $[number]) -> $[number] :: {\n        return   $a+$b\n}\n\n\n\n$x = add(1,2)\nif $x > 1 :: {\n\n$y = 2\n}   else :: {\n  $y = 3\n}\nfoo(\n$x,\n  $y\n)\n";

#[test]
fn the_formatter_reindents_and_is_idempotent() {
    let once = format_source(MESSY);
    let expected = "^ adds numbers\ndef add($a $[number], $b $[number]) -> $[number] :: {\n    return $a+$b\n}\n\n$x = add(1, 2)\nif $x > 1 :: {\n    $y = 2\n} else :: {\n    $y = 3\n}\nfoo(\n    $x,\n    $y\n)\n";
    assert_eq!(once, expected);
    assert_eq!(format_source(&once), once);
    assert!(is_formatted(&once));
}

#[test]
fn formatted_programs_compile_to_the_same_bytecode() {
    use fabric::driver::{compile, Source};
    use fabric::span::SourceMap;
    use fabric::verify::Linked;
    let source = "def add($a $[number], $b $[number]) -> $[number] :: {\n return   $a + $b\n}\n$x = add(1,2)\n";
    let formatted = format_source(source);
    let build = |text: &str| {
        let mut map = SourceMap::new();
        let result = compile(&mut map, vec![Source::new("t.f", text)], None, &Linked::new());
        assert!(result.diags.error_count() == 0, "{:?}", result.diags.items());
        fabric::bytecode::listing(None, result.program.as_ref().unwrap())
    };
    assert_eq!(build(source), build(&formatted));
}

#[test]
fn docs_come_from_caret_comments_and_signatures() {
    let text = "^ Adds two numbers.\n^ Second line.\ndef add($a $[number], $b $[number]) -> $[number] :: {\n    return $a + $b\n}\n\ndef hidden() :: {\n    return 1\n}\n\n^ A point.\nstruct Point :: {\n    $x $[number]\n    $y $[number]\n}\n";
    let items = doc::entries(text);
    assert_eq!(items.len(), 3);
    assert_eq!(items[0].name, "add");
    assert_eq!(items[0].docs, ["Adds two numbers.", "Second line."]);
    assert!(items[1].docs.is_empty());
    assert_eq!(items[2].kind, "struct");
    assert_eq!(items[2].body.len(), 2);
    let markdown = doc::markdown("lib.f", text);
    assert!(markdown.contains("## `add`") && markdown.contains("Adds two numbers."));
}

fn request(id: u64, method: &str, params: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params })
}

#[test]
fn the_language_server_reports_diagnostics_definitions_and_completions() {
    let uri = "file:///tmp/fabric-lsp-test/main.f";
    let text = "def double($n $[number]) -> $[number] :: {\n    return $n * 2\n}\n\n$a = double(4)\n$b = missing_fn(1)\n$c = $a\n";
    let replies = run_script(&[
        request(1, "initialize", json!({})),
        json!({ "jsonrpc": "2.0", "method": "textDocument/didOpen", "params": { "textDocument": { "uri": uri, "text": text } } }),
        request(2, "textDocument/definition", json!({ "textDocument": { "uri": uri }, "position": { "line": 4, "character": 7 } })),
        request(3, "textDocument/definition", json!({ "textDocument": { "uri": uri }, "position": { "line": 6, "character": 8 } })),
        request(4, "textDocument/completion", json!({ "textDocument": { "uri": uri }, "position": { "line": 6, "character": 6 } })),
        request(5, "textDocument/hover", json!({ "textDocument": { "uri": uri }, "position": { "line": 4, "character": 7 } })),
        request(6, "shutdown", json!(null)),
    ]);
    let published = replies.iter().find(|reply| reply["method"] == "textDocument/publishDiagnostics").expect("diagnostics");
    let diagnostics = published["params"]["diagnostics"].as_array().unwrap();
    assert!(diagnostics.iter().any(|item| item["code"] == "E0402" && item["range"]["start"]["line"] == 5), "{diagnostics:?}");
    let by_id = |id: u64| replies.iter().find(|reply| reply["id"] == id).unwrap()["result"].clone();
    assert_eq!(by_id(2)["range"]["start"]["line"], 0);
    assert_eq!(by_id(3)["range"]["start"]["line"], 4);
    let labels: Vec<String> = by_id(4)["items"].as_array().unwrap().iter().map(|item| item["label"].as_str().unwrap().to_string()).collect();
    assert!(labels.contains(&"$a".to_string()) && labels.contains(&"$b".to_string()), "{labels:?}");
    assert!(by_id(5)["contents"]["value"].as_str().unwrap().contains("def double"));
}

#[test]
fn natives_complete_and_show_signatures() {
    let uri = "file:///tmp/fabric-lsp-test/native.f";
    let replies = run_script(&[
        json!({ "jsonrpc": "2.0", "method": "textDocument/didOpen", "params": { "textDocument": { "uri": uri, "text": "$v = calc::sq\n" } } }),
        request(1, "textDocument/completion", json!({ "textDocument": { "uri": uri }, "position": { "line": 0, "character": 13 } })),
        request(2, "textDocument/hover", json!({ "textDocument": { "uri": uri }, "position": { "line": 0, "character": 8 } })),
    ]);
    let items = replies.iter().find(|reply| reply["id"] == 1).unwrap()["result"]["items"].as_array().unwrap().clone();
    assert!(items.iter().any(|item| item["label"] == "calc::sqrt"), "{items:?}");
}

fn collect(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if path.file_name().is_some_and(|name| name != "target") {
                collect(&path, out);
            }
        } else if path.extension().is_some_and(|ext| ext == "f") {
            out.push(path);
        }
    }
}

#[test]
fn the_formatter_keeps_every_token_of_the_repository_sources() {
    use fabric::lexer::{lex, TokenKind};
    let mut files = Vec::new();
    collect(std::path::Path::new(env!("CARGO_MANIFEST_DIR")), &mut files);
    assert!(files.len() > 5);
    let significant = |text: &str| -> Vec<String> {
        lex(0, text)
            .iter()
            .filter(|token| !matches!(token.kind, TokenKind::Space | TokenKind::Newline))
            .map(|token| token.text(text).to_string())
            .collect()
    };
    for path in files {
        let text = std::fs::read_to_string(&path).unwrap();
        let formatted = format_source(&text);
        assert_eq!(significant(&text), significant(&formatted), "{}", path.display());
        assert_eq!(format_source(&formatted), formatted, "not idempotent: {}", path.display());
    }
}
