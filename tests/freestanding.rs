#![cfg(all(feature = "jit", target_os = "linux", target_arch = "x86_64"))]

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn kernels() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("kernels")
}

fn have(tool: &str) -> bool {
    Command::new(tool).arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok()
}

fn linker_available() -> bool {
    have("ld.lld") || have("ld")
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fabric-freestanding-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn build(source: &str, dir: &Path, extra: &[&str]) -> Result<PathBuf, String> {
    let output = dir.join("kernel.elf");
    let result = Command::new(env!("CARGO_BIN_EXE_fabric"))
        .arg("build")
        .arg("--freestanding")
        .arg(kernels().join(source))
        .args(extra)
        .arg("-o")
        .arg(&output)
        .output()
        .unwrap();
    if result.status.success() {
        Ok(output)
    } else {
        Err(String::from_utf8_lossy(&result.stderr).into_owned())
    }
}

fn boot(image: &Path) -> (i32, String) {
    let serial = image.with_extension("serial");
    let _ = std::fs::remove_file(&serial);
    let status = Command::new("timeout")
        .args(["30", "qemu-system-x86_64", "-kernel"])
        .arg(image)
        .args(["-cpu", "max", "-display", "none", "-m", "64", "-no-reboot", "-device", "isa-debug-exit,iobase=0xf4,iosize=0x04", "-serial"])
        .arg(format!("file:{}", serial.display()))
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .unwrap();
    let text = std::fs::read_to_string(&serial).unwrap_or_default();
    (status.code().unwrap_or(-1), text)
}

fn can_boot() -> bool {
    linker_available() && have("qemu-system-x86_64")
}

#[test]
fn boots_and_prints_over_serial() {
    if !can_boot() {
        eprintln!("skipped: needs a linker and qemu-system-x86_64");
        return;
    }
    let dir = scratch("hello");
    let image = build("hello.f", &dir, &["--boot", "multiboot"]).unwrap();
    let (code, text) = boot(&image);
    assert_eq!(text, "hello from fabric\n");
    assert_eq!(code, 1);
}

#[test]
fn interrupts_volatile_access_math_and_faults() {
    if !can_boot() {
        eprintln!("skipped: needs a linker and qemu-system-x86_64");
        return;
    }
    let dir = scratch("irq");
    let image = build("irq.f", &dir, &["--boot", "multiboot"]).unwrap();
    let (code, text) = boot(&image);
    for expected in ["kernel up\n", "volatile 3\n", "sqrt2*1000 1414\n", "2^0.5*1000 1414\n", "breakpoints 2\n", "last vector 3\n", "ten over five 2\n", "page fault vector 14\n", "page fault cr2 5368709120\n"] {
        assert!(text.contains(expected), "missing {expected:?} in {text:?}");
    }
    assert_eq!(code, (5 << 1) | 1);
}

#[test]
fn runtime_failures_reach_the_panic_handler() {
    if !can_boot() {
        eprintln!("skipped: needs a linker and qemu-system-x86_64");
        return;
    }
    let dir = scratch("panic");
    let image = build("panic.f", &dir, &["--boot", "multiboot"]).unwrap();
    let (code, text) = boot(&image);
    assert!(text.ends_with("panic code 1\npanic in function 0\n"), "{text:?}");
    assert_eq!(code, (3 << 1) | 1);
}

#[test]
fn extern_functions_link_against_assembly() {
    if !can_boot() || !have("cc") {
        eprintln!("skipped: needs a linker, a C compiler and qemu-system-x86_64");
        return;
    }
    let dir = scratch("extern");
    let assembly = kernels().join("extern.S");
    let image = build("extern.f", &dir, &["--boot", "multiboot", "--asm", assembly.to_str().unwrap()]).unwrap();
    let (code, text) = boot(&image);
    assert_eq!(text, "7\n");
    assert_eq!(code, 1);
}

#[test]
fn section_attribute_places_functions_and_exports_symbols() {
    if !linker_available() || !have("objdump") {
        eprintln!("skipped: needs a linker and objdump");
        return;
    }
    let dir = scratch("sections");
    let image = build("sections.f", &dir, &["--no-entry", "--boot", "none"]).unwrap();
    let table = Command::new("objdump").arg("-t").arg(&image).output().unwrap();
    let table = String::from_utf8_lossy(&table.stdout).into_owned();
    let line = |name: &str| table.lines().find(|line| line.ends_with(&format!(" {name}"))).unwrap_or_else(|| panic!("no symbol {name} in {table}")).to_string();
    assert!(line("probe").contains(".text.boot"), "{}", line("probe"));
    assert!(line("plain").contains(" .text\t"), "{}", line("plain"));
    assert!(line("probe").contains(" g "));
}

#[test]
fn volatile_accesses_are_not_merged() {
    if !have("objdump") {
        eprintln!("skipped: needs objdump");
        return;
    }
    let dir = scratch("volatile");
    let object = dir.join("sections.o");
    let status = Command::new(env!("CARGO_BIN_EXE_fabric"))
        .args(["build", "--freestanding", "--no-entry", "--emit", "obj"])
        .arg(kernels().join("sections.f"))
        .arg("-o")
        .arg(&object)
        .stdout(Stdio::null())
        .status()
        .unwrap();
    assert!(status.success());
    let listing = Command::new("objdump").args(["-d", "--no-show-raw-insn"]).arg(&object).output().unwrap();
    let listing = String::from_utf8_lossy(&listing.stdout).into_owned();
    let count = |function: &str| {
        let mut inside = false;
        let mut accesses = 0;
        for line in listing.lines() {
            if line.contains('<') && line.ends_with(">:") {
                inside = line.contains(&format!("<fabric:{function}>:"));
                continue;
            }
            if inside && line.contains("mov") && line.contains(",1)") && !line.contains("rsp") && !line.contains("rbp") {
                accesses += 1;
            }
        }
        accesses
    };
    assert_eq!(count("probe"), 4);
    assert!(count("plain") < 4, "plain accesses should be merged, got {}", count("plain"));
}


#[test]
fn exported_raw_blocks_use_native_pointer_parameters_and_results() {
    let dir = scratch("raw-pointer-abi");
    let source = dir.join("pointer.f");
    std::fs::write(
        &source,
        "@unsafe\n@export(\"fabric_echo_pointer\")\ndef echo_pointer($pointer $[raw::Block]) -> $[raw::Block] :: {\n    return $pointer\n}\n",
    )
    .unwrap();
    let object = dir.join("pointer.o");
    let result = Command::new(env!("CARGO_BIN_EXE_fabric"))
        .args(["build", "--freestanding", "--no-entry", "--emit", "obj"])
        .arg(&source)
        .arg("-o")
        .arg(&object)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "native pointer ABI export failed:\n{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(object.is_file(), "pointer ABI object was not written");
    if have("objdump") {
        let symbols = Command::new("objdump").arg("-t").arg(&object).output().unwrap();
        let symbols = String::from_utf8_lossy(&symbols.stdout);
        assert!(symbols.lines().any(|line| line.ends_with(" fabric_echo_pointer")), "missing exported pointer symbol in {symbols}");
    }
}

#[test]
fn heap_values_are_rejected_with_a_clear_error() {
    for source in ["heap.f", "text.f"] {
        let dir = scratch(source);
        let error = build(source, &dir, &[]).unwrap_err();
        assert!(error.contains("E0641"), "{error}");
    }
}

#[test]
fn privileged_instructions_do_not_run_on_the_host() {
    let dir = scratch("host");
    let file = dir.join("host.f");
    std::fs::write(&file, "asm::cli()\n").unwrap();
    let result = Command::new(env!("CARGO_BIN_EXE_fabric")).arg("run").arg(&file).output().unwrap();
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("freestanding"));
}

#[test]
fn unknown_attributes_are_rejected() {
    let dir = scratch("attribute");
    let file = dir.join("attribute.f");
    std::fs::write(&file, "@bogus\ndef f() :: {\n}\n").unwrap();
    let result = Command::new(env!("CARGO_BIN_EXE_fabric")).arg("check").arg(&file).output().unwrap();
    assert!(String::from_utf8_lossy(&result.stderr).contains("E0640"));
}

#[test]
fn atomics_packed_layouts_and_cpuid_on_bare_metal() {
    if !can_boot() {
        eprintln!("skipped: needs qemu-system-x86_64");
        return;
    }
    let dir = scratch("atomics");
    let image = build("atomics.f", &dir, &["--boot", "multiboot"]).unwrap();
    let (code, text) = boot(&image);
    for expected in ["spins 0\n", "held 1\n", "free 0\n", "count 15\n", "size 10\n", "align 1\n", "base offset 2\n", "limit 4095\n", "base 3145728\n"] {
        assert!(text.contains(expected), "missing {expected:?} in {text:?}");
    }
    assert_eq!(code, 1);
}

#[test]
fn naked_functions_inline_assembly_and_init_arrays() {
    if !can_boot() {
        eprintln!("skipped: needs qemu-system-x86_64");
        return;
    }
    let dir = scratch("naked");
    let image = build("naked.f", &dir, &["--boot", "multiboot"]).unwrap();
    let (code, text) = boot(&image);
    assert_eq!(text, "11\n23\nOK\n");
    assert_eq!(code, 1);
}

#[test]
fn both_linkers_produce_bootable_images() {
    if !can_boot() || !have("objcopy") {
        eprintln!("skipped: needs ld, objcopy and qemu-system-x86_64");
        return;
    }
    for linker in ["builtin", "system"] {
        let dir = scratch(&format!("linker-{linker}"));
        let image = build("irq.f", &dir, &["--boot", "multiboot", "--linker", linker]).unwrap();
        let (code, text) = boot(&image);
        assert!(text.contains("breakpoints 2\n"), "{linker}: {text:?}");
        assert_eq!(code, (5 << 1) | 1, "{linker}");
    }
}

#[test]
fn builds_are_reproducible() {
    let first = build("irq.f", &scratch("repro-a"), &["--boot", "multiboot", "--linker", "builtin"]).unwrap();
    let second = build("irq.f", &scratch("repro-b"), &["--boot", "multiboot", "--linker", "builtin"]).unwrap();
    assert_eq!(std::fs::read(first).unwrap(), std::fs::read(second).unwrap());
}

#[test]
fn raw_binary_output_starts_with_the_multiboot_header() {
    let dir = scratch("bin");
    let output = dir.join("kernel.bin");
    let status = Command::new(env!("CARGO_BIN_EXE_fabric"))
        .args(["build", "--freestanding", "--boot", "multiboot", "--emit", "bin"])
        .arg(kernels().join("hello.f"))
        .arg("-o")
        .arg(&output)
        .stdout(Stdio::null())
        .status()
        .unwrap();
    assert!(status.success());
    assert_eq!(&std::fs::read(output).unwrap()[..4], &0x1BAD_B002u32.to_le_bytes());
}

#[test]
fn privileged_code_outside_unsafe_is_rejected() {
    let dir = scratch("unsafe");
    let source = dir.join("k.f");
    std::fs::write(&source, "def f() :: {\n    asm::cli()\n}\n@entry\ndef k() :: {\n    f()\n}\n").unwrap();
    let result = Command::new(env!("CARGO_BIN_EXE_fabric")).args(["build", "--freestanding"]).arg(&source).arg("-o").arg(dir.join("k.elf")).output().unwrap();
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("E0642"));
}

#[test]
fn struct_size_attribute_checks_the_layout() {
    let dir = scratch("layout");
    let file = dir.join("bad.f");
    std::fs::write(&file, "@packed\n@size(8)\nstruct Bad :: {\n    $a $[u8]\n    $b $[u32]\n}\n").unwrap();
    let result = Command::new(env!("CARGO_BIN_EXE_fabric")).arg("check").arg(&file).output().unwrap();
    assert!(String::from_utf8_lossy(&result.stderr).contains("E0643"));
    let result = Command::new(env!("CARGO_BIN_EXE_fabric")).arg("run").arg(kernels().join("layout.f")).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&result.stdout), "7 16 5 8\n");
}

#[test]
fn stack_frame_limit_and_ir_dump() {
    let dir = scratch("frame");
    let error = build("irq.f", &dir, &["--max-frame", "32"]).unwrap_err();
    assert!(error.contains("E0644"), "{error}");
    let dump = |name: &str| {
        let output = dir.join(name);
        let status = Command::new(env!("CARGO_BIN_EXE_fabric"))
            .args(["build", "--freestanding", "--emit", "clif"])
            .arg(kernels().join("irq.f"))
            .arg("-o")
            .arg(&output)
            .stdout(Stdio::null())
            .status()
            .unwrap();
        assert!(status.success());
        std::fs::read_to_string(output.with_extension("clif")).unwrap()
    };
    let (first, second) = (dump("a.elf"), dump("b.elf"));
    assert!(first.contains("function u0:0"));
    assert_eq!(first, second);
}

#[test]
fn qemu_command_returns_the_kernel_exit_code() {
    if !can_boot() {
        eprintln!("skipped: needs qemu-system-x86_64");
        return;
    }
    let result = Command::new(env!("CARGO_BIN_EXE_fabric")).args(["qemu", "--timeout", "30"]).arg(kernels().join("irq.f")).stdout(Stdio::null()).stderr(Stdio::null()).status().unwrap();
    assert_eq!(result.code(), Some(5));
}
