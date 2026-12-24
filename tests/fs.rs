use std::path::PathBuf;

use fabric::diag::Severity;
use fabric::driver::{compile, Build, Source};
use fabric::span::SourceMap;
use fabric::value::Value;
use fabric::verify::Linked;
use fabric::vm::{Machine, SharedBuf};

fn sandbox(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("fs-tests").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("data/sub")).unwrap();
    std::fs::write(dir.join("data/hello.txt"), "hello").unwrap();
    std::fs::write(dir.join("secret.txt"), "outside").unwrap();
    dir
}

fn build(source: &str) -> Build {
    let mut map = SourceMap::new();
    compile(&mut map, vec![Source::new("test.f", source)], None, &Linked::new())
}

fn errors(build: &Build) -> Vec<&'static str> {
    build
        .diags
        .items()
        .iter()
        .filter(|item| item.severity == Severity::Error)
        .map(|item| item.code)
        .collect()
}

fn try_run(name: &str, source: &str) -> Result<Machine, String> {
    let dir = sandbox(name);
    let build = build(source);
    let program = build.program.as_ref().unwrap_or_else(|| panic!("{:#?}", build.diags.items()));
    let mut machine = Machine::new(dir, Box::new(SharedBuf::new()));
    machine.run_main(program).map_err(|error| error.message)?;
    Ok(machine)
}

fn run(name: &str, body: &str) -> Machine {
    let source = format!("$dir $[fs::Dir] >> fs::open(->path:\"data\", ->write:true)\n{body}");
    try_run(name, &source).unwrap()
}

fn fails(name: &str, body: &str) -> String {
    let source = format!("$dir $[fs::Dir] >> fs::open(->path:\"data\", ->write:true)\n{body}");
    try_run(name, &source).err().expect("the program should fail")
}

fn global(machine: &Machine, name: &str) -> Value {
    machine.globals.get(name).unwrap_or_else(|| panic!("no global ${name}")).value.clone()
}

#[test]
fn reads_and_writes_round_trip() {
    let machine = run(
        "roundtrip",
        "$a = fs::read($dir, \"hello.txt\")\nfs::write($dir, \"new.txt\", \"made\")\n$b = fs::read($dir, \"new.txt\")\nfs::append($dir, \"new.txt\", \"+more\")\n$c = fs::read($dir, \"new.txt\")\n",
    );
    assert_eq!(global(&machine, "a"), Value::Text("hello".into()));
    assert_eq!(global(&machine, "b"), Value::Text("made".into()));
    assert_eq!(global(&machine, "c"), Value::Text("made+more".into()));
}

#[test]
fn directory_operations_work_inside_the_handle() {
    let machine = run(
        "ops",
        "fs::mkdir($dir, \"a/b\")\nfs::write($dir, \"a/b/f.txt\", \"x\")\n$listing = fs::list($dir, \".\")\n$file = fs::is_file($dir, \"a/b/f.txt\")\n$folder = fs::is_dir($dir, \"a/b\")\n$gone = fs::exists($dir, \"nope\")\nfs::copy($dir, \"a/b/f.txt\", \"copy.txt\")\nfs::move($dir, \"copy.txt\", \"moved.txt\")\n$moved = fs::read($dir, \"moved.txt\")\nfs::delete($dir, \"moved.txt\")\n$deleted = fs::exists($dir, \"moved.txt\")\n",
    );
    assert_eq!(global(&machine, "listing"), Value::Text("a/\nhello.txt\nsub/".into()));
    assert_eq!(global(&machine, "file"), Value::Bool(true));
    assert_eq!(global(&machine, "folder"), Value::Bool(true));
    assert_eq!(global(&machine, "gone"), Value::Bool(false));
    assert_eq!(global(&machine, "moved"), Value::Text("x".into()));
    assert_eq!(global(&machine, "deleted"), Value::Bool(false));
}

#[test]
fn parent_components_are_rejected() {
    let error = fails("dotdot", "$x = fs::read($dir, \"../secret.txt\")\n");
    assert!(error.contains("`..`"), "{error}");
    let error = fails("dotdot_inner", "$x = fs::read($dir, \"sub/../../secret.txt\")\n");
    assert!(error.contains("`..`"), "{error}");
}

#[test]
fn absolute_paths_are_rejected() {
    let error = fails("absolute", "$x = fs::read($dir, \"/etc/hostname\")\n");
    assert!(error.contains("absolute"), "{error}");
}

#[test]
fn empty_paths_are_rejected() {
    let error = fails("empty", "$x = fs::read($dir, \"\")\n");
    assert!(error.contains("empty"), "{error}");
}

#[cfg(unix)]
#[test]
fn symlinks_cannot_escape_the_directory() {
    let dir = sandbox("symlink");
    std::os::unix::fs::symlink(dir.join("secret.txt"), dir.join("data/link.txt")).unwrap();
    std::os::unix::fs::symlink(&dir, dir.join("data/up")).unwrap();
    for body in ["$x = fs::read($dir, \"link.txt\")\n", "fs::write($dir, \"up/new.txt\", \"leak\")\n"] {
        let source = format!("$dir $[fs::Dir] >> fs::open(->path:\"data\", ->write:true)\n{body}");
        let built = build(&source);
        let program = built.program.as_ref().unwrap();
        let mut machine = Machine::new(dir.clone(), Box::new(SharedBuf::new()));
        let error = machine.run_main(program).err().expect("escape must fail").message;
        assert!(error.contains("outside the directory"), "{error}");
    }
    assert!(!dir.join("new.txt").exists());
}

#[test]
fn handles_are_read_only_by_default() {
    let source = "$dir $[fs::Dir] >> fs::open(->path:\"data\")\n$x = fs::read($dir, \"hello.txt\")\nfs::write($dir, \"new.txt\", \"no\")\n";
    let error = try_run("readonly", source).err().expect("write must fail");
    assert!(error.contains("read-only"), "{error}");
}

#[test]
fn every_mutating_operation_checks_write_permission() {
    for statement in [
        "fs::write($dir, \"a\", \"x\")",
        "fs::append($dir, \"a\", \"x\")",
        "fs::mkdir($dir, \"d\")",
        "fs::delete($dir, \"hello.txt\")",
        "fs::copy($dir, \"hello.txt\", \"b\")",
        "fs::move($dir, \"hello.txt\", \"b\")",
    ] {
        let source = format!("$dir $[fs::Dir] >> fs::open(->path:\"data\")\n{statement}\n");
        let error = try_run("readonly_all", &source).err().expect(statement);
        assert!(error.contains("read-only"), "{statement}: {error}");
    }
}

#[test]
fn narrowing_restricts_to_a_subdirectory() {
    let machine = run(
        "narrow",
        "fs::write($dir, \"sub/inner.txt\", \"deep\")\n$sub $[fs::Dir] >> fs::narrow($dir, ->path:\"sub\", ->write:true)\n$deep = fs::read($sub, \"inner.txt\")\nfs::write($sub, \"second.txt\", \"two\")\n$outer = fs::read($dir, \"sub/second.txt\")\n",
    );
    assert_eq!(global(&machine, "deep"), Value::Text("deep".into()));
    assert_eq!(global(&machine, "outer"), Value::Text("two".into()));
    let error = fails("narrow_escape", "$sub $[fs::Dir] >> fs::narrow($dir, ->path:\"sub\")\n$x = fs::read($sub, \"../hello.txt\")\n");
    assert!(error.contains("`..`"), "{error}");
}

#[test]
fn narrowing_can_drop_write_permission() {
    let error = fails("narrow_ro", "$ro $[fs::Dir] >> fs::narrow($dir, ->path:\".\")\nfs::write($ro, \"x.txt\", \"no\")\n");
    assert!(error.contains("read-only"), "{error}");
}

#[test]
fn narrowing_cannot_gain_write_permission() {
    let source = "$ro $[fs::Dir] >> fs::open(->path:\"data\")\n$rw $[fs::Dir] >> fs::narrow($ro, ->path:\"sub\", ->write:true)\n";
    let error = try_run("narrow_gain", source).err().expect("must fail");
    assert!(error.contains("cannot be narrowed into a writable"), "{error}");
}

#[test]
fn narrowing_to_a_file_or_missing_path_fails() {
    let error = fails("narrow_file", "$x $[fs::Dir] >> fs::narrow($dir, ->path:\"hello.txt\")\n");
    assert!(error.contains("not a directory"), "{error}");
    let error = fails("narrow_missing", "$x $[fs::Dir] >> fs::narrow($dir, ->path:\"nope\")\n");
    assert!(error.contains("cannot open"), "{error}");
}

#[test]
fn the_handle_cannot_delete_itself() {
    let error = fails("self_delete", "fs::delete($dir, \".\")\n");
    assert!(error.contains("cannot be deleted"), "{error}");
}

#[test]
fn closing_consumes_the_handle() {
    let b = build("$dir $[fs::Dir] >> fs::open(->path:\"data\")\nfs::close(move $dir)\n$x = fs::read($dir, \"hello.txt\")\n");
    assert!(errors(&b).contains(&"E0630"), "{:#?}", b.diags.items());
    let b = build("$dir $[fs::Dir] >> fs::open(->path:\"data\")\nfs::close($dir)\n");
    assert!(errors(&b).contains(&"E0632"), "{:#?}", b.diags.items());
}

#[test]
fn create_makes_the_directory_and_needs_write() {
    let machine = try_run(
        "create",
        "$dir $[fs::Dir] >> fs::open(->path:\"fresh/inside\", ->write:true, ->create:true)\nfs::write($dir, \"f.txt\", \"ok\")\n$ok = fs::exists($dir, \"f.txt\")\n",
    )
    .unwrap();
    assert_eq!(global(&machine, "ok"), Value::Bool(true));
    let error = try_run("create_ro", "$dir $[fs::Dir] >> fs::open(->path:\"fresh\", ->create:true)\n").err().expect("must fail");
    assert!(error.contains("needs `->write:true`"), "{error}");
}

#[test]
fn opening_a_missing_or_non_directory_path_fails() {
    let error = try_run("missing", "$dir $[fs::Dir] >> fs::open(->path:\"nope\")\n").err().expect("must fail");
    assert!(error.contains("cannot open"), "{error}");
    let error = try_run("notdir", "$dir $[fs::Dir] >> fs::open(->path:\"secret.txt\")\n").err().expect("must fail");
    assert!(error.contains("not a directory"), "{error}");
}

#[test]
fn handles_pass_into_functions_as_typed_parameters() {
    let machine = run(
        "functions",
        "def load($d $[fs::Dir], $name $[string]) :: {\n    return fs::read($d, $name)\n}\n$text = load($dir, \"hello.txt\")\n",
    );
    assert_eq!(global(&machine, "text"), Value::Text("hello".into()));
}

#[test]
fn functions_cannot_open_directories() {
    let b = build("def sneak() :: {\n    $d $[fs::Dir] >> fs::open(->path:\"data\")\n    return fs::read($d, \"hello.txt\")\n}\n$x = sneak()\n");
    assert!(errors(&b).contains(&"E0622"), "{:#?}", b.diags.items());
}

#[test]
fn directory_arguments_must_be_directories() {
    let b = build("$x = fs::read(\"data\", \"hello.txt\")\n");
    assert!(!errors(&b).is_empty());
}

#[test]
fn directories_are_capabilities_and_need_binding() {
    let b = build("$d = fs::open(->path:\"data\")\n");
    assert!(!errors(&b).is_empty(), "{:#?}", b.diags.items());
}

#[test]
fn open_requires_a_labeled_path() {
    let b = build("$d $[fs::Dir] >> fs::open(\"data\")\n");
    assert!(!errors(&b).is_empty(), "{:#?}", b.diags.items());
}

#[test]
fn directory_programs_survive_bytecode_encoding() {
    let source = "$dir $[fs::Dir] >> fs::open(->path:\"data\")\n$x = fs::exists($dir, \"hello.txt\")\n";
    let built = build(source);
    let program = built.program.as_ref().unwrap();
    let bytes = fabric::codec::encode(program, None);
    let image = fabric::codec::decode(&bytes).unwrap();
    let mut machine = Machine::new(sandbox("encoded"), Box::new(SharedBuf::new()));
    machine.run_main(&image.program).unwrap();
    assert_eq!(global(&machine, "x"), Value::Bool(true));
}
