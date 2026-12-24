use std::collections::BTreeSet;
use std::path::Path;

use fabric::codes::{explain, lookup, CODES};
use fabric::diag::{render_all, render_json, Severity};
use fabric::driver::{compile, Source};
use fabric::span::SourceMap;
use fabric::verify::Linked;

fn emitted_codes() -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    let mut stack = vec![Path::new(env!("CARGO_MANIFEST_DIR")).join("src")];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|ext| ext == "rs") && !path.ends_with("codes.rs") {
                let text = std::fs::read_to_string(&path).unwrap();
                let bytes = text.as_bytes();
                for start in 0..bytes.len().saturating_sub(7) {
                    let window = &bytes[start..start + 7];
                    if window[0] == b'"'
                        && matches!(window[1], b'E' | b'W' | b'R' | b'V')
                        && window[2..6].iter().all(u8::is_ascii_digit)
                        && window[6] == b'"'
                    {
                        found.insert(String::from_utf8_lossy(&window[1..6]).into_owned());
                    }
                }
            }
        }
    }
    found
}

#[test]
fn every_emitted_code_is_documented() {
    let missing: Vec<String> = emitted_codes().into_iter().filter(|code| lookup(code).is_none()).collect();
    assert!(missing.is_empty(), "codes without an explanation: {missing:?}");
}

#[test]
fn documented_codes_are_unique_and_complete() {
    let mut seen = BTreeSet::new();
    for info in CODES {
        assert!(seen.insert(info.code), "{} is listed twice", info.code);
        assert!(!info.title.is_empty() && !info.help.is_empty(), "{} needs a title and help", info.code);
    }
    assert!(explain("E0630").unwrap().contains("moved"));
}

fn compile_errors(source: &str) -> (SourceMap, fabric::diag::Diagnostics) {
    let mut map = SourceMap::new();
    let build = compile(&mut map, vec![Source::new("test.f", source)], None, &Linked::new());
    (map, build.diags)
}

#[test]
fn ownership_mistakes_carry_applicable_fixes() {
    let (_, diags) = compile_errors("$d $[fs::Dir] >> fs::open(->path:\".\")\nfs::close($d)\n");
    let item = diags.items().iter().find(|item| item.code == "E0632").unwrap();
    assert_eq!(item.suggestions.len(), 1);
    assert_eq!(item.suggestions[0].replacement, "move $d");

    let (_, diags) = compile_errors("$d $[fs::Dir] >> fs::open(->path:\".\")\n$e $[fs::Dir] >> $d\n");
    let item = diags.items().iter().find(|item| item.code == "E0631").unwrap();
    assert_eq!(item.suggestions[0].replacement, "move $d");
}

#[test]
fn human_output_shows_the_corrected_line_and_points_at_explain() {
    let (map, diags) = compile_errors("$d $[fs::Dir] >> fs::open(->path:\".\")\nfs::close($d)\n");
    let text = render_all(&map, &diags, false);
    assert!(text.contains("help: write `move $d`"), "{text}");
    assert!(text.contains("fs::close(move $d)"), "{text}");
    assert!(text.contains("fabric explain E0632"), "{text}");
}

#[test]
fn json_output_includes_labels_and_suggestions() {
    let (map, diags) = compile_errors("$a = 1\n$b = move $a\n$c = $a\n");
    let json = render_json(&map, &diags);
    assert!(json.contains("\"labels\":[{"), "{json}");
    assert!(json.contains("value moved here"), "{json}");
    let (map, diags) = compile_errors("$d $[fs::Dir] >> fs::open(->path:\".\")\nfs::close($d)\n");
    let json = render_json(&map, &diags);
    assert!(json.contains("\"replacement\":\"move $d\""), "{json}");
}

#[test]
fn misspelled_names_get_replacement_suggestions() {
    let (_, diags) = compile_errors("$counter = 1\n$x = $countr\n");
    let item = diags.items().iter().find(|item| item.code == "E0201").unwrap();
    assert_eq!(item.suggestions[0].replacement, "$counter");
    let (_, diags) = compile_errors("def render() :: {\n}\nrendr()\n");
    let item = diags.items().iter().find(|item| item.code == "E0402").unwrap();
    assert_eq!(item.suggestions[0].replacement, "render");
}

#[test]
fn the_old_end_keyword_suggests_a_closing_brace() {
    let (_, diags) = compile_errors("end\n");
    let item = diags.items().iter().find(|item| item.code == "E0102").unwrap();
    assert_eq!(item.suggestions[0].replacement, "}");
}

#[test]
fn identical_diagnostics_are_reported_once() {
    let (_, mut diags) = compile_errors("$a = 1\n$b = move $a\n$c = $a\n");
    let before = diags.items().len();
    let copy = diags.items().to_vec();
    for item in copy {
        diags.error(item.code, item.span, item.message.clone());
    }
    diags.sort();
    assert_eq!(diags.items().len(), before);
    assert!(diags.items().iter().all(|item| item.severity == Severity::Error));
}
