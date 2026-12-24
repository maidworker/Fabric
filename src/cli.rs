// custom compiler - trademarked by wudk

use std::fs;
use std::io::{self, IsTerminal};
use std::path::{Path, PathBuf};

use crate::ast::dump_program;
use crate::bundle;
use crate::bytecode::{listing, Program};
use crate::codec;
use crate::codes;
use crate::diag::{render_all, render_json, render_short, Diagnostics};
use crate::driver::{self, compile, Build, Source};
use crate::fpm;
use crate::host::world::encode_ppm;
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
    snapshot: Option<String>,
    headless: bool,
    native: bool,
    native_report: bool,
    profile: bool,
    flame: Option<String>,
    max_steps: Option<u64>,
    max_depth: Option<usize>,
    no_sources: bool,
    stats: bool,
    filter: Option<String>,
    list: bool,
    color: Option<bool>,
    positional: Vec<String>,
    program_args: Vec<String>,
    breakpoints: Vec<String>,
    freestanding: bool,
    boot: Option<String>,
    linker_script: Option<String>,
    base: Option<String>,
    asm_files: Vec<String>,
    emit: Option<String>,
    no_entry: bool,
    max_frame: Option<String>,
    linker: Option<String>,
    timeout: Option<String>,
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
        snapshot: None,
        headless: false,
        native: false,
        native_report: false,
        profile: false,
        flame: None,
        max_steps: None,
        max_depth: None,
        no_sources: false,
        stats: false,
        filter: None,
        list: false,
        color: None,
        positional: Vec::new(),
        program_args: Vec::new(),
        breakpoints: Vec::new(),
        freestanding: false,
        boot: None,
        linker_script: None,
        base: None,
        asm_files: Vec::new(),
        emit: None,
        no_entry: false,
        max_frame: None,
        linker: None,
        timeout: None,
    };
    let mut index = 0;
    while index < args.len() {
        let arg = args[index].as_str();
        if arg == "--" {
            opts.program_args = args[index + 1..].to_vec();
            break;
        }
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
            "--headless" => opts.headless = true,
            "--native" => opts.native = true,
            "--profile" => opts.profile = true,
            "--flame" => {
                opts.profile = true;
                opts.flame = Some(value(&mut index).ok_or_else(|| usage_error("`--flame` needs a path"))?)
            }
            "--native-report" => {
                opts.native = true;
                opts.native_report = true;
            }
            "--snapshot" => {
                opts.snapshot = Some(value(&mut index).ok_or_else(|| usage_error("`--snapshot` needs a path"))?)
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
            "--break" => {
                let spec = value(&mut index).ok_or_else(|| usage_error("`--break` needs a line or FILE:LINE"))?;
                opts.breakpoints.push(spec)
            }
            "--freestanding" => opts.freestanding = true,
            "--no-entry" => opts.no_entry = true,
            "--timeout" => opts.timeout = Some(value(&mut index).ok_or_else(|| usage_error("`--timeout` needs a number of seconds"))?),
            "--linker" => opts.linker = Some(value(&mut index).ok_or_else(|| usage_error("`--linker` needs `builtin` or `system`"))?),
            "--max-frame" => opts.max_frame = Some(value(&mut index).ok_or_else(|| usage_error("`--max-frame` needs a byte count"))?),
            "--boot" => opts.boot = Some(value(&mut index).ok_or_else(|| usage_error("`--boot` needs `multiboot` or `none`"))?),
            "--linker-script" => opts.linker_script = Some(value(&mut index).ok_or_else(|| usage_error("`--linker-script` needs a path"))?),
            "--base" => opts.base = Some(value(&mut index).ok_or_else(|| usage_error("`--base` needs an address"))?),
            "--asm" | "--link" => opts.asm_files.push(value(&mut index).ok_or_else(|| usage_error("`--asm` needs a file"))?),
            "--emit" => opts.emit = Some(value(&mut index).ok_or_else(|| usage_error("`--emit` needs `elf` or `obj`"))?),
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
    #[cfg(feature = "window")]
    if !opts.headless && opts.snapshot.is_none() {
        machine.world = crate::host::World::with_platform(Box::new(crate::host::native::NativePlatform::new()));
    }
    if let Some(steps) = opts.max_steps {
        machine.limits.max_steps = Some(steps);
    }
    if let Some(depth) = opts.max_depth {
        machine.limits.max_depth = depth;
    }
    machine.native = opts.native && !opts.profile;
    machine.profile = opts.profile;
    machine.state.args = opts.program_args.clone();
    machine.state.program = opts.positional.first().cloned().unwrap_or_default();
    let result = machine.run_main(program);
    machine.flush();
    if let Some(message) = &machine.native_error {
        eprintln!("note: native compilation unavailable, ran on the VM: {message}");
    }
    if opts.profile {
        eprint!("{}", machine.state.trace_report());
        if let Some(path) = &opts.flame {
            if let Err(error) = fs::write(path, machine.state.trace_flame()) {
                eprintln!("error: cannot write {path}: {error}");
            }
        }
    }
    if opts.native_report {
        for (name, status) in machine.native_report().unwrap_or(&[]) {
            match status {
                Ok(()) => eprintln!("native: {name} compiled"),
                Err(reason) => eprintln!("native: {name} stays on the VM: {reason}"),
            }
        }
    }
    #[cfg(not(feature = "window"))]
    if machine.world.windows_opened() > 0 && opts.snapshot.is_none() {
        eprintln!("note: this build has no native window support, so windows were headless; rebuild with the default `window` feature");
    }
    if let Some(path) = &opts.snapshot {
        match machine.world.last_presented() {
            Some((extent, rgba)) => {
                if let Err(error) = fs::write(path, encode_ppm(extent, rgba)) {
                    eprintln!("error: cannot write snapshot {path}: {error}");
                    return 1;
                }
            }
            None => {
                eprintln!("error: --snapshot: the program never presented a frame");
                return 1;
            }
        }
    }
    match result {
        Ok(()) => 0,
        Err(error) => {
            if let Some(code) = error.exit {
                return code;
            }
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

#[cfg(feature = "jit")]
fn cmd_freestanding(opts: &Opts, target: &Target, program: &crate::bytecode::Program) -> Result<i32, Fail> {
    use crate::jit::freestanding::{self, Boot, LinkOptions};
    let max_frame = match &opts.max_frame {
        Some(text) => Some(text.parse::<u32>().map_err(|_| usage_error("`--max-frame` needs a whole number of bytes"))?),
        None => None,
    };
    let options = freestanding::Options { max_depth: opts.max_depth.unwrap_or(256) as u32, no_entry: opts.no_entry, max_frame, capture_ir: opts.emit.as_deref() == Some("clif") };
    let built = freestanding::compile(program, &options).map_err(|errors| errors.join("\n"))?;
    let output = match &opts.output {
        Some(path) => PathBuf::from(path),
        None => PathBuf::from("target").join(format!("{}.elf", target.name)),
    };
    if let Some(parent) = output.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent).map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
    }
    let boot = match opts.boot.as_deref() {
        None | Some("none") => Boot::None,
        Some("multiboot") => Boot::Multiboot,
        Some(other) => return Err(usage_error(format!("`--boot` must be `multiboot` or `none`, not `{other}`"))),
    };
    let base = match &opts.base {
        Some(text) => {
            let trimmed = text.trim_start_matches("0x");
            u64::from_str_radix(trimmed, if text.starts_with("0x") { 16 } else { 10 }).map_err(|_| usage_error("`--base` needs an address like 0x100000"))?
        }
        None => 0x10_0000,
    };
    let linker = match opts.linker.as_deref() {
        None | Some("auto") => freestanding::Linker::Auto,
        Some("builtin") => freestanding::Linker::Builtin,
        Some("system") => freestanding::Linker::System,
        Some(other) => return Err(usage_error(format!("`--linker` must be `builtin` or `system`, not `{other}`"))),
    };
    let raw_binary = opts.emit.as_deref() == Some("bin");
    let link_options = LinkOptions {
        linker: if raw_binary { freestanding::Linker::Builtin } else { linker },
        raw_binary,
        boot,
        script: opts.linker_script.as_ref().map(PathBuf::from),
        base,
        extra: opts.asm_files.iter().map(PathBuf::from).collect(),
    };
    let map_path = output.with_extension("map");
    fs::write(&map_path, &built.map).map_err(|e| format!("cannot write {}: {e}", map_path.display()))?;
    if opts.emit.as_deref() == Some("clif") {
        let path = output.with_extension("clif");
        fs::write(&path, &built.clif).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
        println!("Wrote the Cranelift IR of every compiled function to {} (deterministic: the same program gives the same text)", path.display());
        return Ok(0);
    }
    if opts.emit.as_deref() == Some("obj") {
        fs::write(&output, &built.object).map_err(|e| format!("cannot write {}: {e}", output.display()))?;
        let stem = output.with_extension("");
        fs::write(stem.with_extension("rt.o"), freestanding::RUNTIME_OBJECT).map_err(|e| e.to_string())?;
        fs::write(stem.with_extension("boot.o"), freestanding::BOOT_OBJECT).map_err(|e| e.to_string())?;
        fs::write(stem.with_extension("ld"), freestanding::linker_script(&built, &link_options)).map_err(|e| e.to_string())?;
        println!("Generated {} plus .rt.o, .boot.o and .ld next to it ({} bytes of code and data)", output.display(), built.object.len());
        return Ok(0);
    }
    let note = freestanding::link(&built, &output, &link_options)?;
    println!("{note}");
    println!("Symbol map: {}", map_path.display());
    Ok(0)
}

#[cfg(not(feature = "jit"))]
fn cmd_freestanding(_opts: &Opts, _target: &Target, _program: &crate::bytecode::Program) -> Result<i32, Fail> {
    Err("this build of Fabric has no native backend; rebuild with the `jit` feature".to_string().into())
}

fn cmd_qemu(mut opts: Opts, cwd: &Path) -> Result<i32, Fail> {
    let seconds: u64 = match &opts.timeout {
        Some(text) => text.parse().map_err(|_| usage_error("`--timeout` needs a whole number of seconds"))?,
        None => 30,
    };
    let directory = std::env::temp_dir().join(format!("fabric-qemu-{}", std::process::id()));
    fs::create_dir_all(&directory).map_err(|e| format!("cannot create {}: {e}", directory.display()))?;
    let image = directory.join("kernel.elf");
    opts.freestanding = true;
    if opts.boot.is_none() {
        opts.boot = Some("multiboot".into());
    }
    opts.output = Some(image.to_string_lossy().into_owned());
    let status = cmd_build(&opts, cwd)?;
    if status != 0 {
        let _ = fs::remove_dir_all(&directory);
        return Ok(status);
    }
    let program = std::env::var("FABRIC_QEMU").unwrap_or_else(|_| "qemu-system-x86_64".into());
    let mut child = std::process::Command::new(&program)
        .args(["-kernel"])
        .arg(&image)
        .args(["-cpu", "max", "-display", "none", "-serial", "stdio", "-monitor", "none", "-m", "128", "-no-reboot", "-device", "isa-debug-exit,iobase=0xf4,iosize=0x04"])
        .spawn()
        .map_err(|e| format!("cannot run {program}: {e} (install qemu-system-x86_64 or set FABRIC_QEMU)"))?;
    let started = std::time::Instant::now();
    let code = loop {
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            break status.code();
        }
        if started.elapsed().as_secs() >= seconds {
            let _ = child.kill();
            let _ = child.wait();
            let _ = fs::remove_dir_all(&directory);
            eprintln!("qemu: the kernel did not exit within {seconds} seconds (write the exit code to port 0xf4 with `asm::outl` to finish)");
            return Ok(124);
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    };
    let _ = fs::remove_dir_all(&directory);
    Ok(match code {
        Some(value) if value & 1 == 1 => value >> 1,
        Some(value) => {
            eprintln!("qemu exited with status {value} without a kernel exit code");
            if value == 0 { 125 } else { value }
        }
        None => 125,
    })
}

fn cmd_build(opts: &Opts, cwd: &Path) -> Result<i32, Fail> {
    let target = resolve_target(opts.positional.first().map(String::as_str), cwd)?;
    let (map, build) = compile_target(&target)?;
    if !report(&map, &build.diags, opts) {
        return Ok(1);
    }
    let program = build.program.as_ref().ok_or("internal error: no program was produced")?;
    if opts.freestanding {
        return cmd_freestanding(opts, &target, program);
    }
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

fn cmd_debug(opts: &Opts, cwd: &Path) -> Result<i32, Fail> {
    let (program, map, base) = if is_image(opts.positional.first()) {
        let (program, map) = load_image(Path::new(&opts.positional[0]))?;
        (program, map, cwd.to_path_buf())
    } else {
        let target = resolve_target(opts.positional.first().map(String::as_str), cwd)?;
        let (map, build) = compile_target(&target)?;
        if !report(&map, &build.diags, opts) {
            return Ok(1);
        }
        let program = build.program.ok_or("internal error: no program was produced")?;
        (program, map, execution_root(&target.entry))
    };
    let mut session = crate::debug::Session::new(map.clone(), Box::new(io::BufReader::new(io::stdin())), Box::new(io::stdout()));
    for spec in &opts.breakpoints {
        session.add_break(spec)?;
    }
    let mut machine = Machine::new(base, Box::new(io::stdout()));
    if let Some(steps) = opts.max_steps {
        machine.limits.max_steps = Some(steps);
    }
    if let Some(depth) = opts.max_depth {
        machine.limits.max_depth = depth;
    }
    machine.state.args = opts.program_args.clone();
    machine.state.program = opts.positional.first().cloned().unwrap_or_default();
    machine.debugger = Some(Box::new(session));
    let result = machine.run_main(&program);
    machine.flush();
    match result {
        Ok(()) => {
            println!("the program finished");
            Ok(0)
        }
        Err(error) => {
            if let Some(code) = error.exit {
                println!("the program stopped");
                return Ok(code);
            }
            eprint!("{}", render_all(&map, &error.diagnostics(&map), opts.use_color()));
            Ok(1)
        }
    }
}

fn cmd_bundle(opts: &Opts, cwd: &Path) -> Result<i32, Fail> {
    let target = resolve_target(opts.positional.first().map(String::as_str), cwd)?;
    let (map, build) = compile_target(&target)?;
    if !report(&map, &build.diags, opts) {
        return Ok(1);
    }
    let program = build.program.as_ref().ok_or("internal error: no program was produced")?;
    let image = codec::encode(program, if opts.no_sources { None } else { Some(&map) });
    let suffix = if cfg!(windows) { ".exe" } else { "" };
    let output = match &opts.output {
        Some(path) => PathBuf::from(path),
        None => PathBuf::from("target").join(format!("{}{suffix}", target.name)),
    };
    let me = std::env::current_exe().map_err(|e| format!("cannot locate the running fabric binary: {e}"))?;
    let flags = if opts.native { bundle::NATIVE } else { 0 } | if opts.headless { bundle::HEADLESS } else { 0 };
    let size = bundle::write_executable(&me, flags, &image, &output)?;
    println!("{}: bundle successful", target.entry.display());
    println!("Generated {} ({} bytes, runs without fabric installed)", output.display(), size);
    Ok(0)
}

fn run_bundled(payload: bundle::Payload, args: Vec<String>) -> i32 {
    let image = match codec::decode(&payload.image) {
        Ok(image) => image,
        Err(error) => {
            eprintln!("error: the bundled program is corrupt: {error}");
            return 1;
        }
    };
    if let Err(errors) = verify(&image.program, &Linked::new()) {
        eprintln!("error: the bundled program failed verification");
        for error in errors {
            eprintln!("  {error}");
        }
        return 1;
    }
    let map = image.source_map();
    let mut opts = parse_opts(&[]).unwrap_or_else(|_| unreachable!());
    opts.native = payload.flags & bundle::NATIVE != 0;
    opts.headless = payload.flags & bundle::HEADLESS != 0 || std::env::var_os("FABRIC_HEADLESS").is_some();
    opts.program_args = args;
    opts.positional = vec![std::env::current_exe().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default()];
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    run_program(&image.program, &map, cwd, &opts)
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

#[cfg(feature = "jit")]
fn cmd_native(opts: &Opts, cwd: &Path) -> Result<i32, Fail> {
    let program = if is_image(opts.positional.first()) {
        load_image(Path::new(&opts.positional[0]))?.0
    } else {
        let target = resolve_target(opts.positional.first().map(String::as_str), cwd)?;
        let (map, build) = compile_target(&target)?;
        if !report(&map, &build.diags, opts) {
            return Ok(1);
        }
        build.program.ok_or("internal error: no program was produced")?
    };
    let mut sources: Vec<&crate::bytecode::Function> = vec![&*program.main];
    sources.extend(program.functions.values().map(|function| &**function));
    let hints = crate::jit::global_hints(&sources);
    let mut targets = std::collections::HashSet::new();
    for function in &sources {
        for op in &function.code {
            if let crate::bytecode::Op::MakeClosure(name, _) = op {
                targets.insert(name.clone());
            }
        }
    }
    let jit = crate::jit::Jit::compile(program.functions.values(), &hints, &targets).map_err(|e| format!("native compilation failed: {e}"))?;
    for (name, status) in jit.report() {
        match status {
            Ok(()) => println!("native  {name}"),
            Err(reason) => println!("vm      {name}: {reason}"),
        }
    }
    println!("vm      <main>: the main program always runs on the VM");
    Ok(0)
}

#[cfg(not(feature = "jit"))]
fn cmd_native(_opts: &Opts, _cwd: &Path) -> Result<i32, Fail> {
    Err("this build of Fabric has no native backend; rebuild with the `jit` feature".to_string().into())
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

fn gather_sources(paths: &[String], cwd: &Path) -> Result<Vec<PathBuf>, Fail> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        let Ok(entries) = fs::read_dir(dir) else { return };
        let mut entries: Vec<_> = entries.flatten().map(|entry| entry.path()).collect();
        entries.sort();
        for path in entries {
            let name = path.file_name().and_then(|name| name.to_str()).unwrap_or("");
            if path.is_dir() {
                if !matches!(name, "target" | "packages" | ".git" | "vendor") && !name.starts_with('.') {
                    walk(&path, out);
                }
            } else if path.extension().and_then(|ext| ext.to_str()) == Some("f") {
                out.push(path);
            }
        }
    }
    let roots: Vec<PathBuf> = if paths.is_empty() { vec![find_root(cwd).unwrap_or_else(|| cwd.to_path_buf())] } else { paths.iter().map(PathBuf::from).collect() };
    let mut files = Vec::new();
    for root in roots {
        if root.is_dir() {
            walk(&root, &mut files);
        } else if root.exists() {
            files.push(root);
        } else {
            return Err(Fail { message: format!("cannot read {}: No such file or directory", root.display()), code: 2, hint: None });
        }
    }
    Ok(files)
}

fn cmd_fmt(args: &[String], cwd: &Path) -> Result<i32, Fail> {
    let check = args.iter().any(|arg| arg == "--check");
    let stdout = args.iter().any(|arg| arg == "--stdout");
    let paths: Vec<String> = args.iter().filter(|arg| !arg.starts_with("--")).cloned().collect();
    let mut changed = Vec::new();
    for path in gather_sources(&paths, cwd)? {
        let text = fs::read_to_string(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        let formatted = crate::fmt::format_source(&text);
        if stdout {
            print!("{formatted}");
            continue;
        }
        if formatted != text {
            changed.push(path.clone());
            if !check {
                fs::write(&path, formatted).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
            }
        }
    }
    for path in &changed {
        println!("{} {}", if check { "would reformat" } else { "reformatted" }, path.display());
    }
    Ok(if check && !changed.is_empty() { 1 } else { 0 })
}

fn cmd_doc(args: &[String], cwd: &Path) -> Result<i32, Fail> {
    let mut output = None;
    let mut paths = Vec::new();
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        if arg == "-o" || arg == "--output" {
            output = iter.next().cloned();
        } else {
            paths.push(arg.clone());
        }
    }
    let mut text = String::new();
    for path in gather_sources(&paths, cwd)? {
        let source = fs::read_to_string(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        if crate::doc::entries(&source).is_empty() {
            continue;
        }
        text.push_str(&crate::doc::markdown(&path.display().to_string(), &source));
    }
    match output {
        Some(path) => fs::write(&path, text).map_err(|e| format!("cannot write {path}: {e}"))?,
        None => print!("{text}"),
    }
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
    qemu [FILE]      Build a freestanding kernel and boot it in QEMU (serial on stdout, exit code from port 0xf4, --timeout S)
    run --profile    Time every function call and print a report (--flame FILE writes folded stacks); runs on the VM
    bundle [FILE]    Write one self-contained executable (-o OUT, --native, --headless, --no-sources; FABRIC_HEADLESS=1 forces headless at run time)
    run [FILE]       Execute a source file, project, or .fbc file
    debug [FILE]     Step through a program: breakpoints (--break [FILE:]LINE), step, next, finish, locals, backtrace; commands come from stdin
    test [PATH...]   Run Fabric tests (`^ expect:` comments)
    bind HEADER      Generate Fabric bindings from a C header (-I -isystem -D --name --library -o -v)
    fmt [PATH...]    Format .f files in place (--check to verify, --stdout to print)
    doc [PATH...]    Write Markdown reference from `^` comments and signatures (-o FILE)
    lsp              Start the language server on stdin/stdout

INSPECTION COMMANDS:
    ast [FILE]       Print the syntax tree with source spans
    bytecode [FILE]  Print the bytecode listing (source or .fbc)
    verify [FILE]    Run the bytecode verifier and print its report
    native [FILE]    Show which functions the native backend compiles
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
    --native                      Compile eligible functions to machine code with Cranelift
    --freestanding                `build`: ahead-of-time ELF with no host OS (kernels)
    --boot <multiboot|none>       Freestanding boot stub (default none)
    --no-entry                    Freestanding: do not require an @entry function
    --linker-script <FILE>        Freestanding: use this linker script
    --base <ADDR>                 Freestanding: load address (default 0x100000)
    --asm <FILE>                  Freestanding: link an extra .o, .S or .asm file
    --emit <elf|bin|obj|clif>     Freestanding: link, raw binary, object only, or Cranelift IR
    --linker <builtin|system>     Freestanding: the built-in linker (default) or ld/lld
    --max-frame <BYTES>           Freestanding: fail if a function reserves more stack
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
        "qemu" => cmd_qemu(parse_opts(rest)?, &cwd),
        "bundle" => cmd_bundle(&parse_opts(rest)?, &cwd),
        "debug" => cmd_debug(&parse_opts(rest)?, &cwd),
        "run" => cmd_run(&parse_opts(rest)?, &cwd),
        "bytecode" => cmd_bytecode(&parse_opts(rest)?, &cwd),
        "native" => cmd_native(&parse_opts(rest)?, &cwd),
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
        "bind" => crate::cheader::bind_command(rest).map_err(Fail::from),
        "fmt" => cmd_fmt(rest, &cwd),
        "doc" => cmd_doc(rest, &cwd),
        "lsp" if rest.is_empty() => Ok(crate::lsp::serve()),
        path if args.len() == 1 && (path.ends_with(".f") || path.ends_with(".fbc")) => {
            cmd_run(&parse_opts(args)?, &cwd)
        }
        _ => Err(usage_error("invalid command or arguments")),
    }
}

pub fn main_with(args: Vec<String>) -> i32 {
    if let Some(payload) = bundle::embedded() {
        return run_bundled(payload, args);
    }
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
