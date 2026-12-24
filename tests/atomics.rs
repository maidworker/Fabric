#![cfg(feature = "jit")]

use fabric::diag::Severity;
use fabric::driver::{compile, Source};
use fabric::span::SourceMap;
use fabric::value::Value;
use fabric::verify::Linked;
use fabric::vm::{Machine, SharedBuf};

fn run(source: &str, native: bool) -> Result<Machine, String> {
    let mut map = SourceMap::new();
    let build = compile(&mut map, vec![Source::new("test.f", source)], None, &Linked::new());
    let errors: Vec<_> = build.diags.items().iter().filter(|item| item.severity == Severity::Error).collect();
    assert!(errors.is_empty(), "{errors:#?}");
    let program = build.program.as_ref().unwrap();
    let mut machine = Machine::new(std::env::temp_dir(), Box::new(SharedBuf::new()));
    machine.native = native;
    machine.run_main(program).map_err(|error| error.message)?;
    Ok(machine)
}

fn number(machine: &Machine, name: &str) -> f64 {
    match &machine.globals.get(name).unwrap().value {
        Value::Num(n) => *n,
        other => panic!("${name} is {other:?}"),
    }
}

const WORK: &str = r#"
def work($b $[raw::Block]) -> $[number] :: {
    raw::atomic_store(->block:$b, ->offset:0, ->type:"u32", ->value:5, ->order:"release")
    $old = raw::atomic_add(->block:$b, ->offset:0, ->type:"u32", ->value:7, ->order:"relaxed")
    $x = raw::atomic_cas(->block:$b, ->offset:0, ->type:"u32", ->expected:12, ->desired:100)
    $y = raw::atomic_cas(->block:$b, ->offset:0, ->type:"u32", ->expected:12, ->desired:200)
    $z = raw::atomic_exchange(->block:$b, ->offset:8, ->type:"i64", ->value:-3, ->order:"acq_rel")
    $w = raw::atomic_load(->block:$b, ->offset:8, ->type:"i64", ->order:"acquire")
    $v = raw::atomic_or(->block:$b, ->offset:16, ->type:"u8", ->value:240)
    $u = raw::atomic_sub(->block:$b, ->offset:24, ->type:"i16", ->value:5)
    $t = raw::atomic_xor(->block:$b, ->offset:32, ->type:"u16", ->value:65535)
    $s = raw::atomic_and(->block:$b, ->offset:32, ->type:"u16", ->value:255)
    raw::fence(->order:"seq_cst")
    raw::compiler_fence()
    $f = raw::atomic_load(->block:$b, ->offset:0, ->type:"u32")
    return $old * 1000000 + $x * 10000 + $y * 100 + $z + $w * 3 + $v + $u * 7 + $f + $t + $s
}

def bad($b $[raw::Block]) -> $[number] :: {
    return raw::atomic_load(->block:$b, ->offset:2, ->type:"u32")
}

def fill_copy($b $[raw::Block]) -> $[number] :: {
    raw::fill(->block:$b, ->offset:0, ->length:16, ->value:7)
    raw::copy(->from:$b, ->from_offset:0, ->to:$b, ->to_offset:4, ->length:12)
    return raw::load(->block:$b, ->offset:15, ->type:"u8") + raw::load(->block:$b, ->offset:0, ->type:"u8")
}

$b $[raw::Block] >> raw::alloc(->bytes:64, ->align:16)
$result = work($b)
$filled = fill_copy($b)
"#;

#[test]
fn atomics_fence_fill_and_copy_agree_with_the_vm() {
    let vm = run(WORK, false).unwrap();
    let native = run(WORK, true).unwrap();
    assert_eq!(number(&vm, "result"), number(&native, "result"));
    assert_eq!(number(&vm, "filled"), 14.0);
    assert_eq!(number(&native, "filled"), 14.0);
    let report = native.native_report().unwrap();
    for function in ["work", "bad", "fill_copy"] {
        assert!(report.iter().any(|(name, status)| &**name == function && status.is_ok()), "{function} was not compiled");
    }
}

#[test]
fn misaligned_atomics_fail_the_same_way() {
    let source = format!("{WORK}\n$e = bad($b)\n");
    let vm = run(&source, false).err().unwrap();
    let native = run(&source, true).err().unwrap();
    assert_eq!(vm, native);
    assert!(vm.contains("aligned to 4 bytes"), "{vm}");
}

const BLEND: &str = r#"
@unsafe
def blend($b $[raw::Block], $m $[raw::Block]) -> $[number] :: {
    for $i in 0 to 16 :: {
        raw::store(->block:$b, ->offset:$i * 4, ->type:"u32", ->value:$i * 1052688)
        raw::store(->block:$m, ->offset:$i, ->type:"u8", ->value:$i * 17)
    }
    raw::blend32(->block:$b, ->offset:0, ->count:8, ->color:16744448, ->alpha:93)
    raw::blend32(->block:$b, ->offset:32, ->count:4, ->color:1193046, ->alpha:255)
    raw::mask32(->block:$b, ->offset:0, ->mask:$m, ->mask_offset:0, ->count:16, ->color:255)
    $sum = 0
    for $i in 0 to 16 :: {
        $sum += raw::load(->block:$b, ->offset:$i * 4, ->type:"u32") % 1000003
    }
    return $sum
}

$b $[raw::Block] >> raw::alloc(->bytes:64, ->align:16)
$m $[raw::Block] >> raw::alloc(->bytes:16)
$result = blend($b, $m)
"#;

#[test]
fn pixel_blends_agree_with_the_vm() {
    let vm = run(BLEND, false).unwrap();
    let native = run(BLEND, true).unwrap();
    assert_eq!(number(&vm, "result"), number(&native, "result"));
    let report = native.native_report().unwrap();
    assert!(report.iter().any(|(name, status)| &**name == "blend" && status.is_ok()), "blend was not compiled");
}
