// custom compiler - trademarked by wudk

use std::collections::BTreeSet;
use std::fs;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};

use crate::bytecode::{listing, Program};
use crate::codec;
use crate::diag::{render_all, Severity};
use crate::driver::compile;
use crate::project::{collect_sources, execution_root, find_root};
use crate::span::SourceMap;
use crate::verify::{verify, Linked};
use crate::vm::{Limits, Machine, SharedBuf};

#[derive(Default, Debug, PartialEq)]
pub struct Expectations {
    pub output: Option<Vec<String>>,
    pub errors: BTreeSet<String>,
    pub warnings: BTreeSet<String>,
    pub runtime: Vec<String>,
}

pub fn parse_expectations(source: &str) -> Expectations {
    let mut found = Expectations::default();
    for line in source.lines() {
        let Some(comment) = line.trim_start().strip_prefix('^') else {
            continue;
        };
        let comment = comment.trim_start();
        if let Some(rest) = comment.strip_prefix("expect-error:") {
            found.errors.extend(rest.split_whitespace().map(str::to_string));
        } else if let Some(rest) = comment.strip_prefix("expect-warning:") {
            found.warnings.extend(rest.split_whitespace().map(str::to_string));
        } else if let Some(rest) = comment.strip_prefix("expect-runtime-error:") {
            found.runtime.push(rest.trim().to_string());
        } else if let Some(rest) = comment.strip_prefix("expect:") {
            let text = rest.strip_prefix(' ').unwrap_or(rest);
            found.output.get_or_insert_with(Vec::new).push(text.trim_end().to_string());
        }
    }
    found
}

#[derive(Debug)]
pub struct Outcome {
    pub path: String,
    pub passed: bool,
    pub detail: String,
}

#[derive(Debug, Default)]
pub struct Summary {
    pub outcomes: Vec<Outcome>,
}

impl Summary {
    pub fn passed(&self) -> usize {
        self.outcomes.iter().filter(|o| o.passed).count()
    }

    pub fn failed(&self) -> usize {
        self.outcomes.len() - self.passed()
    }

    pub fn ok(&self) -> bool {
        self.failed() == 0
    }

    pub fn render(&self) -> String {
        let mut out = String::new();
        for outcome in &self.outcomes {
            out.push_str(&format!(
                "test {} ... {}\n",
                outcome.path,
                if outcome.passed { "ok" } else { "FAILED" }
            ));
        }
        if !self.ok() {
            out.push_str("\nfailures:\n");
            for outcome in self.outcomes.iter().filter(|o| !o.passed) {
                out.push_str(&format!("\n--- {} ---\n{}\n", outcome.path, outcome.detail.trim_end()));
            }
        }
        out.push_str(&format!(
            "\ntest result: {}. {} passed; {} failed\n",
            if self.ok() { "ok" } else { "FAILED" },
            self.passed(),
            self.failed()
        ));
        out
    }
}

fn walk(directory: &Path, files: &mut Vec<PathBuf>) -> Result<(), String> {
    let mut entries: Vec<_> = fs::read_dir(directory)
        .map_err(|e| format!("cannot read {}: {e}", directory.display()))?
        .flatten()
        .collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if path.is_dir() {
            if !matches!(name.as_str(), "target" | "packages" | ".git") {
                walk(&path, files)?;
            }
        } else if path.extension().and_then(|e| e.to_str()) == Some("f") {
            files.push(path);
        }
    }
    Ok(())
}

pub fn discover(paths: &[PathBuf], cwd: &Path) -> Result<Vec<PathBuf>, String> {
    let mut files = Vec::new();
    if paths.is_empty() {
        let root = find_root(cwd).unwrap_or_else(|| cwd.to_path_buf());
        let tests = root.join("tests");
        if !tests.is_dir() {
            return Err(format!("no tests directory found at {}", tests.display()));
        }
        walk(&tests, &mut files)?;
        for file in &mut files {
            if let Ok(relative) = file.strip_prefix(cwd) {
                *file = relative.to_path_buf();
            }
        }
    }
    for path in paths {
        if path.is_dir() {
            walk(path, &mut files)?;
        } else if path.is_file() {
            files.push(path.clone());
        } else {
            return Err(format!("no such test file or directory: {}", path.display()));
        }
    }
    if files.is_empty() {
        return Err("no .f test files found".to_string());
    }
    Ok(files)
}

fn execute(program: &Program, base: &Path) -> (String, Result<(), String>) {
    let buffer = SharedBuf::new();
    let mut machine = Machine::new(base.to_path_buf(), Box::new(buffer.clone()));
    machine.limits = Limits {
        max_steps: Some(20_000_000),
        max_depth: 1000,
    };
    let result = machine.run_main(program).map_err(|e| e.message.clone());
    (buffer.contents(), result)
}

fn check(path: &Path) -> Result<(), String> {
    let text = fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let text = text.trim_start_matches('\u{feff}').to_string();
    let expected = parse_expectations(&text);

    let sources = collect_sources(path, &text)?;
    let mut map = SourceMap::new();
    let build = compile(&mut map, sources, None, &Linked::new());

    let error_codes: BTreeSet<String> = build
        .diags
        .items()
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| d.code.to_string())
        .collect();
    let warning_codes: BTreeSet<String> = build
        .diags
        .items()
        .iter()
        .filter(|d| d.severity == Severity::Warning)
        .map(|d| d.code.to_string())
        .collect();

    if !expected.errors.is_empty() {
        if error_codes != expected.errors {
            return Err(format!(
                "expected errors {:?}, found {:?}\n{}",
                expected.errors,
                error_codes,
                render_all(&map, &build.diags, false)
            ));
        }
        return Ok(());
    }

    let Some(program) = build.program.as_ref() else {
        return Err(format!("compilation failed\n{}", render_all(&map, &build.diags, false)));
    };

    let missing: Vec<&String> = expected.warnings.difference(&warning_codes).collect();
    if !missing.is_empty() {
        return Err(format!(
            "expected warnings {missing:?} were not reported; found {warning_codes:?}"
        ));
    }

    let base = execution_root(path);
    let (output, result) = execute(program, &base);

    match (&result, expected.runtime.is_empty()) {
        (Err(message), false) => {
            for wanted in &expected.runtime {
                if !message.contains(wanted.as_str()) {
                    return Err(format!("runtime error `{message}` does not contain `{wanted}`"));
                }
            }
        }
        (Err(message), true) => return Err(format!("runtime error: {message}\noutput so far:\n{output}")),
        (Ok(()), false) => return Err(format!("expected a runtime error containing {:?}, but the run succeeded", expected.runtime)),
        (Ok(()), true) => {}
    }

    if let Some(lines) = &expected.output {
        let actual: Vec<String> = output.lines().map(|l| l.trim_end().to_string()).collect();
        if &actual != lines {
            return Err(format!(
                "output mismatch\n--- expected ---\n{}\n--- actual ---\n{}",
                lines.join("\n"),
                actual.join("\n")
            ));
        }
    }

    let bytes = codec::encode(program, Some(&map));
    let image = codec::decode(&bytes).map_err(|e| format!("bytecode round-trip failed to decode: {e}"))?;
    if listing(None, &image.program) != listing(None, program) {
        return Err("bytecode round-trip changed the program".to_string());
    }
    if let Err(errors) = verify(&image.program, &Linked::new()) {
        return Err(format!("decoded bytecode failed verification: {}", errors[0]));
    }
    let (again, again_result) = execute(&image.program, &base);
    if again != output || again_result != result {
        return Err("decoded bytecode behaved differently from the original".to_string());
    }
    Ok(())
}

pub fn run_file(path: &Path) -> Outcome {
    let display = path.display().to_string();
    let result = catch_unwind(AssertUnwindSafe(|| check(path)));
    match result {
        Ok(Ok(())) => Outcome {
            path: display,
            passed: true,
            detail: String::new(),
        },
        Ok(Err(detail)) => Outcome {
            path: display,
            passed: false,
            detail,
        },
        Err(_) => Outcome {
            path: display,
            passed: false,
            detail: "the compiler panicked while running this test".to_string(),
        },
    }
}

pub fn run_all(files: &[PathBuf], filter: Option<&str>) -> Summary {
    let mut summary = Summary::default();
    for file in files {
        if let Some(filter) = filter {
            if !file.display().to_string().contains(filter) {
                continue;
            }
        }
        summary.outcomes.push(run_file(file));
    }
    summary
}
