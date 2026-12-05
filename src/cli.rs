// custom compiler - trademarked by wudk

use std::fs;
use std::io::{self, IsTerminal};
use std::path::{Path, PathBuf};

use crate::ast::dump_program;
use crate::bytecode::{listing, Program};
use crate::codec;
use crate::codes;
use crate::diag::{render_all, render_json, render_short, Diagnostics};
use crate::driver::{self, compile, Build, Source};
use crate::fpm;
use crate::lexer::{lex, TokenKind, KEYWORDS};
use crate::natives::RESERVED_NAMESPACES;
use crate::project::{self, collect_sources, execution_root, find_root, load_project};
use crate::repl;
use crate::span::SourceMap;
use crate::testrunner;
use crate::verify::{verify, Linked, VerifyReport};
use crate::vm::Machine;

const VERSION: &str = env!("CARGO_PKG_VERSION");
const BUILTINS: [&str; 6] = ["wait", "yield", "run", "dispatch", "clean", "release"];

struct Fail {
    message: String,
    code: i32,
    hint: Option<&'static str>,
}

impl From<String> for Fail {
    fn from(message: String) -> Self {
        Fail {
            message,
            code: 1,
            hint: None,
        }
    }
}

impl From<&str> for Fail {
    fn from(message: &str) -> Self {
        Fail::from(message.to_string())
    }
}

impl From<fpm::Fail> for Fail {
    fn from(fail: fpm::Fail) -> Self {
        Fail {
            message: fail.message,
            code: if fail.usage { 2 } else { 1 },
            hint: None,
        }
    }
}

fn usage_error(message: impl Into<String>) -> Fail {
    Fail {
        message: message.into(),
        code: 2,
        hint: Some("Run 'fabric --help' for usage."),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Format {
    Human,
    Short,
    Json,
}

struct Opts {
    format: Format,
    deny_warnings: bool,
    output: Option<String>,
    max_steps: Option<u64>,
    max_depth: Option<usize>,
    no_sources: bool,
    stats: bool,
    filter: Option<String>,
    list: bool,
    color: Option<bool>,
    positional: Vec<String>,
}

fn parse_number<T: std::str::FromStr>(flag: &str, value: Option<&String>) -> Result<T, Fail> {
    value
        .ok_or_else(|| usage_error(format!("`{flag}` needs a value")))?
        .parse()
        .map_err(|_| usage_error(format!("`{flag}` needs a non-negative whole number")))
}

fn parse_opts(args: &[String]) -> Result<Opts, Fail> {
    let mut opts = Opts {
        format: Format::Human,
        deny_warnings: false,
        output: None,
        max_steps: None,
        max_depth: None,
        no_sources: false,
        stats: false,
        filter: None,
        list: false,
        color: None,
        positional: Vec::new(),
    };
    let mut index = 0;
    while index < args.len() {
        let arg = args[index].as_str();
        let (flag, inline) = match arg.split_once('=') {
            Some((flag, value)) if flag.starts_with("--") => (flag, Some(value.to_string())),
            _ => (arg, None),
        };
        let value = |index: &mut usize| -> Option<String> {
            inline.clone().or_else(|| {
                *index += 1;
                args.get(*index).cloned()
            })
        };
        match flag {
            "--format" => {
                opts.format = match value(&mut index).as_deref() {
                    Some("human") => Format::Human,
                    Some("short") => Format::Short,
                    Some("json") => Format::Json,
                    _ => return Err(usage_error("`--format` must be human, short, or json")),
                }
            }
            "--deny-warnings" | "-D" => opts.deny_warnings = true,
            "-o" | "--output" => {
                opts.output = Some(value(&mut index).ok_or_else(|| usage_error("`-o` needs a path"))?)
            }
            "--max-steps" => {
                let given = value(&mut index);
                opts.max_steps = Some(parse_number(flag, given.as_ref())?)
            }
            "--max-depth" => {
                let given = value(&mut index);
                opts.max_depth = Some(parse_number(flag, given.as_ref())?)
            }
            "--filter" => {
                opts.filter = Some(value(&mut index).ok_or_else(|| usage_error("`--filter` needs a value"))?)
            }
            "--no-sources" => opts.no_sources = true,
            "--stats" => opts.stats = true,
            "--list" => opts.list = true,
            "--no-color" => opts.color = Some(false),
            "--color" => {
                opts.color = match value(&mut index).as_deref() {
                    Some("always") => Some(true),
                    Some("never") => Some(false),
                    Some("auto") => None,
                    _ => return Err(usage_error("`--color` must be always, never, or auto")),
                }
            }
            other if other.starts_with('-') && other.len() > 1 => {
                return Err(usage_error(format!("unknown option `{other}`")));
            }
            _ => opts.positional.push(arg.to_string()),
        }
        index += 1;
    }
    Ok(opts)
}

impl Opts {
    fn use_color(&self) -> bool {
        self.color
            .unwrap_or_else(|| io::stderr().is_terminal() && std::env::var_os("NO_COLOR").is_none())
    }
}

struct Target {
    entry: PathBuf,
    name: String,
    text: String,
}

fn resolve_target(arg: Option<&str>, cwd: &Path) -> Result<Target, Fail> {
    let entry = match arg {
        Some(arg) => {
            let path = PathBuf::from(arg);
            if path.is_dir() {
                let project = load_project(&path)?;
                project.entry_path()
            } else {
                path
            }
        }
        None => {
            let root = find_root(cwd).ok_or_else(|| Fail {
                message: format!("cannot read {}: No such file or directory", cwd.join("Fabric.toml").display()),
                code: 1,
                hint: Some("Run this command inside a Fabric project or provide a .f file."),
            })?;
            let project = load_project(&root)?;
            if root == cwd {
                PathBuf::from(".").join(&project.manifest.entry)
            } else {
                project.entry_path()
            }
        }
    };

    if entry.extension().and_then(|e| e.to_str()) != Some("f") {
        return Err(Fail {
            message: "expected a Fabric source file ending in .f".to_string(),
            code: 2,
            hint: None,
        });
    }
    let text = fs::read_to_string(&entry).map_err(|e| format!("{}: {e}", entry.display()))?;
    let root = execution_root(&entry);
    let name = load_project(&root)
        .ok()
        .map(|p| p.manifest.name)
        .or_else(|| entry.file_stem().map(|s| s.to_string_lossy().into_owned()))
        .unwrap_or_else(|| "output".to_string());
    Ok(Target {
        entry,
        name,
        text: text.trim_start_matches('\u{feff}').to_string(),
    })
}

fn compile_target(target: &Target) -> Result<(SourceMap, Build), Fail> {
    let sources = collect_sources(&target.entry, &target.text)?;
    let mut map = SourceMap::new();
    let build = compile(&mut map, sources, None, &Linked::new());
    Ok((map, build))
}

fn report(map: &SourceMap, diags: &Diagnostics, opts: &Opts) -> bool {
    match opts.format {
        Format::Human => {
            eprint!("{}", render_all(map, diags, opts.use_color()));
            let errors = diags.error_count();
            if errors > 0 {
                eprintln!("error: aborting due to {errors} previous error(s)");
            }
        }
        Format::Short => {
            for item in diags.items() {
                eprintln!("{}", render_short(map, item));
            }
        }
        Format::Json => println!("{}", render_json(map, diags)),
    }
    if diags.has_errors() {
        return false;
    }
    if opts.deny_warnings && diags.warning_count() > 0 {
        if opts.format != Format::Json {
            eprintln!("error: aborting because warnings are denied (--deny-warnings)");
        }
        return false;
    }
    true
}

fn stats_text(report: &VerifyReport) -> String {
    format!(
        "  functions: {}\n  instructions: {}\n  max stack: {}\n  unreachable instructions: {}\n",
        report.functions, report.instructions, report.max_stack, report.unreachable
    )
}

fn load_image(path: &Path) -> Result<(Program, SourceMap), Fail> {
    let bytes = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let image = codec::decode(&bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    if let Err(errors) = verify(&image.program, &Linked::new()) {
        let lines: Vec<String> = errors.iter().map(|e| format!("  {e}")).collect();
        return Err(format!("{}: bytecode failed verification\n{}", path.display(), lines.join("\n")).into());
    }
    let map = image.source_map();
    Ok((image.program, map))
}

fn run_program(program: &Program, map: &SourceMap, base: PathBuf, opts: &Opts) -> i32 {
    let mut machine = Machine::new(base, Box::new(io::stdout()));
    if let Some(steps) = opts.max_steps {
        machine.limits.max_steps = Some(steps);
    }
    if let Some(depth) = opts.max_depth {
        machine.limits.max_depth = depth;
    }
    let result = machine.run_main(program);
    machine.flush();
    match result {
        Ok(()) => 0,
        Err(error) => {
            eprint!("{}", render_all(map, &error.diagnostics(map), opts.use_color()));
            1
        }
    }
}

fn is_image(arg: Option<&String>) -> bool {
    arg.is_some_and(|a| a.ends_with(".fbc"))
}

fn cmd_check(opts: &Opts, cwd: &Path) -> Result<i32, Fail> {
    let target = resolve_target(opts.positional.first().map(String::as_str), cwd)?;
    let (map, build) = compile_target(&target)?;
    if !report(&map, &build.diags, opts) {
        return Ok(1);
    }
    if opts.format != Format::Json {
        println!("{}: compilation successful", target.entry.display());
        if opts.stats {
            if let Some(report) = &build.report {
                print!("{}", stats_text(report));
            }
        }
    }
    Ok(0)
}

fn cmd_build(opts: &Opts, cwd: &Path) -> Result<i32, Fail> {
    let target = resolve_target(opts.positional.first().map(String::as_str), cwd)?;
    let (map, build) = compile_target(&target)?;
    if !report(&map, &build.diags, opts) {
        return Ok(1);
    }
    let program = build.program.as_ref().ok_or("internal error: no program was produced")?;
    let output = match &opts.output {
        Some(path) => PathBuf::from(path),
        None => PathBuf::from("target").join(format!("{}.fbc", target.name)),
    };
    if let Some(parent) = output.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent).map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
    }
    let bytes = codec::encode(program, if opts.no_sources { None } else { Some(&map) });
    fs::write(&output, &bytes).map_err(|e| format!("cannot write build output: {e}"))?;
    println!("{}: build successful", target.entry.display());
    println!("Generated {} ({} bytes)", output.display(), bytes.len());
    if opts.stats {
        if let Some(report) = &build.report {
            print!("{}", stats_text(report));
        }
    }
    Ok(0)
}

fn cmd_run(opts: &Opts, cwd: &Path) -> Result<i32, Fail> {
    if is_image(opts.positional.first()) {
        let (program, map) = load_image(Path::new(&opts.positional[0]))?;
        return Ok(run_program(&program, &map, cwd.to_path_buf(), opts));
    }
    let target = resolve_target(opts.positional.first().map(String::as_str), cwd)?;
    let (map, build) = compile_target(&target)?;
    if !report(&map, &build.diags, opts) {
        return Ok(1);
    }
    let program = build.program.as_ref().ok_or("internal error: no program was produced")?;
    Ok(run_program(program, &map, execution_root(&target.entry), opts))
}

fn cmd_bytecode(opts: &Opts, cwd: &Path) -> Result<i32, Fail> {
    if is_image(opts.positional.first()) {
        let (program, map) = load_image(Path::new(&opts.positional[0]))?;
        print!("{}", listing(Some(&map), &program));
        return Ok(0);
    }
    let target = resolve_target(opts.positional.first().map(String::as_str), cwd)?;
    let (map, build) = compile_target(&target)?;
    if !report(&map, &build.diags, opts) {
        return Ok(1);
    }
    let program = build.program.as_ref().ok_or("internal error: no program was produced")?;
    print!("{}", listing(Some(&map), program));
    Ok(0)
}

fn cmd_ast(opts: &Opts, cwd: &Path) -> Result<i32, Fail> {
    let target = resolve_target(opts.positional.first().map(String::as_str), cwd)?;
    let mut map = SourceMap::new();
    let mut diags = Diagnostics::new();
    let modules = driver::parse_sources(
        &mut map,
        vec![Source::new(target.entry.display().to_string(), target.text.clone())],
        &mut diags,
    );
    diags.sort();
    if diags.has_errors() {
        report(&map, &diags, opts);
        return Ok(1);
    }
    print!("{}", dump_program(&map, &crate::ast::Program { modules }));
    Ok(0)
}

fn cmd_verify(opts: &Opts, cwd: &Path) -> Result<i32, Fail> {
    if is_image(opts.positional.first()) {
        let path = Path::new(&opts.positional[0]);
        let (program, _) = load_image(path)?;
        let report = verify(&program, &Linked::new()).map_err(|e| format!("{}: {}", path.display(), e[0]))?;
        println!("{}: verified", path.display());
        print!("{}", stats_text(&report));
        return Ok(0);
    }
    let target = resolve_target(opts.positional.first().map(String::as_str), cwd)?;
    let (map, build) = compile_target(&target)?;
    if !report(&map, &build.diags, opts) {
        return Ok(1);
    }
    println!("{}: verified", target.entry.display());
    if let Some(report) = &build.report {
        print!("{}", stats_text(report));
    }
    Ok(0)
}

fn cmd_explain(opts: &Opts) -> Result<i32, Fail> {
    match opts.positional.as_slice() {
        [] => {
            for info in codes::CODES {
                println!("{}  {}", info.code, info.title);
            }
            Ok(0)
        }
        [code] => match codes::explain(code) {
            Some(text) => {
                print!("{text}");
                Ok(0)
            }
            None => Err(format!("unknown diagnostic code `{code}`").into()),
        },
        _ => Err(usage_error("`explain` takes one diagnostic code")),
    }
}

fn cmd_test(opts: &Opts, cwd: &Path) -> Result<i32, Fail> {
    let paths: Vec<PathBuf> = opts.positional.iter().map(PathBuf::from).collect();
    let files = testrunner::discover(&paths, cwd)?;
    if opts.list {
        for file in &files {
            println!("{}", file.display());
        }
        return Ok(0);
    }
    let summary = testrunner::run_all(&files, opts.filter.as_deref());
    print!("{}", summary.render());
    Ok(if summary.ok() { 0 } else { 1 })
}

fn highlight(source: &str) -> String {
    let mut out = String::new();
    let mut cursor = 0;
    for token in lex(0, source) {
        let start = token.span.start as usize;
        let end = token.span.end as usize;
        if start > cursor {
            out.push_str(&source[cursor..start]);
        }
        cursor = end;
        let text = &source[start..end];
        let code = match token.kind {
            TokenKind::Comment => 90,
            TokenKind::Str => 32,
            TokenKind::Type => 36,
            TokenKind::Var => 94,
            TokenKind::Lib => 95,
            TokenKind::Borrow => 91,
            TokenKind::Number => 33,
            TokenKind::Name if KEYWORDS.contains(&text) => 35,
            TokenKind::Name if BUILTINS.contains(&text) || RESERVED_NAMESPACES.contains(&text) => 96,
            TokenKind::Name => 93,
            TokenKind::Symbol => 37,
            TokenKind::Space | TokenKind::Newline | TokenKind::Bad => {
                out.push_str(text);
                continue;
            }
        };
        out.push_str(&format!("\x1b[{code}m{text}\x1b[0m"));
    }
    if cursor < source.len() {
        out.push_str(&source[cursor..]);
    }
    out
}

fn cmd_color(opts: &Opts) -> Result<i32, Fail> {
    let [path] = opts.positional.as_slice() else {
        return Err(usage_error("`--color` takes one source file"));
    };
    let source = fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    print!("{}", highlight(source.trim_start_matches('\u{feff}')));
    Ok(0)
}

pub fn help() -> String {
    format!(
        "Fabric {VERSION} — programming language toolchain

USAGE:
    fabric new <NAME>
    fabric <COMMAND> [FILE]
    fabric <FILE>

PROJECT COMMANDS:
    new <NAME>       Create a Fabric project
    check [FILE]     Compile-check a source file or project
    build [FILE]     Compile and write a verified .fbc bytecode file
    run [FILE]       Execute a source file, project, or .fbc file
    test [PATH...]   Run Fabric tests (`^ expect:` comments)

INSPECTION COMMANDS:
    ast [FILE]       Print the syntax tree with source spans
    bytecode [FILE]  Print the bytecode listing (source or .fbc)
    verify [FILE]    Run the bytecode verifier and print its report
    explain [CODE]   Explain a diagnostic code, or list all codes

PACKAGE COMMANDS:
    package [--out DIR]  Build a checksummed .fpkg archive of this project
    pkg <COMMAND>        Run any fpm command (install, list, tree, verify ...)

CONSOLE:
    repl             Start the interactive console (also `console`)

OPTIONS:
    --format <human|short|json>   Diagnostic output format
    --deny-warnings, -D           Treat warnings as errors
    --color=<always|never|auto>   Colour diagnostics
    -o <PATH>                     Output path for `build`
    --no-sources                  Do not embed sources in .fbc files
    --stats                       Print verifier statistics
    --max-steps <N>               Abort a run after N instructions
    --max-depth <N>               Limit call depth
    --filter <TEXT>               Only run tests whose path contains TEXT
    --list                        List tests without running them

OTHER COMMANDS:
    --color <FILE>   Print syntax-highlighted source
    --bytecode <FILE> Display generated bytecode
    --version        Display the Fabric version
    --help           Display this help message
"
    )
}

fn dispatch(args: &[String]) -> Result<i32, Fail> {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let Some(first) = args.first() else {
        print!("{}", help());
        return Ok(0);
    };
    let rest = &args[1..];
    match first.as_str() {
        "--help" | "-h" | "help" if rest.is_empty() => {
            print!("{}", help());
            Ok(0)
        }
        "--version" | "-V" | "version" if rest.is_empty() => {
            println!("Fabric {VERSION}");
            Ok(0)
        }
        "new" => match rest {
            [name] => {
                print!("{}", fpm::new_project(&cwd, name)?);
                Ok(0)
            }
            _ => Err(usage_error("invalid command or arguments")),
        },
        "--color" | "color" => cmd_color(&parse_opts(rest)?),
        "--bytecode" => cmd_bytecode(&parse_opts(rest)?, &cwd),
        "check" => cmd_check(&parse_opts(rest)?, &cwd),
        "build" => cmd_build(&parse_opts(rest)?, &cwd),
        "run" => cmd_run(&parse_opts(rest)?, &cwd),
        "bytecode" => cmd_bytecode(&parse_opts(rest)?, &cwd),
        "ast" => cmd_ast(&parse_opts(rest)?, &cwd),
        "verify" => cmd_verify(&parse_opts(rest)?, &cwd),
        "explain" => cmd_explain(&parse_opts(rest)?),
        "test" => cmd_test(&parse_opts(rest)?, &cwd),
        "repl" | "console" if rest.is_empty() => Ok(repl::interactive()),
        "package" => {
            let mut forwarded = vec!["package".to_string()];
            forwarded.extend(rest.iter().cloned());
            print!("{}", fpm::execute(&forwarded, &cwd)?);
            Ok(0)
        }
        "pkg" if !rest.is_empty() => Ok(fpm::main_with(rest.to_vec())),
        path if args.len() == 1 && (path.ends_with(".f") || path.ends_with(".fbc")) => {
            cmd_run(&parse_opts(args)?, &cwd)
        }
        _ => Err(usage_error("invalid command or arguments")),
    }
}

pub fn main_with(args: Vec<String>) -> i32 {
    match dispatch(&args) {
        Ok(code) => code,
        Err(fail) => {
            eprintln!("error: {}", fail.message);
            if let Some(hint) = fail.hint {
                eprintln!("{hint}");
            }
            fail.code
        }
    }
}

pub fn project_name(root: &Path) -> Option<String> {
    project::load_project(root).ok().map(|p| p.manifest.name)
}
