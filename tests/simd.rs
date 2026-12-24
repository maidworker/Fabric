use fabric::diag::Severity;
use fabric::driver::{compile, Source};
use fabric::simd::Lanes;
use fabric::span::SourceMap;
use fabric::value::Value;
use fabric::verify::Linked;
use fabric::vm::{Machine, SharedBuf};

fn build(source: &str) -> (Vec<String>, Option<fabric::bytecode::Program>) {
    let mut map = SourceMap::new();
    let build = compile(&mut map, vec![Source::new("test.f", source)], None, &Linked::new());
    let codes = build.diags.items().iter().filter(|item| item.severity == Severity::Error).map(|item| item.code.to_string()).collect();
    (codes, build.program)
}

fn run(source: &str, native: bool) -> Result<Machine, String> {
    let (codes, program) = build(source);
    assert!(codes.is_empty(), "{codes:?}");
    let program = program.unwrap();
    let mut machine = Machine::new(std::env::temp_dir(), Box::new(SharedBuf::new()));
    machine.native = native;
    machine.run_main(&program).map_err(|error| error.message)?;
    Ok(machine)
}

fn global(machine: &Machine, name: &str) -> Value {
    machine.globals.get(name).unwrap_or_else(|| panic!("no global ${name}")).value.clone()
}

fn lanes(machine: &Machine, name: &str) -> Vec<f64> {
    match global(machine, name) {
        Value::Vec(lanes) => (0..lanes.len()).map(|index| lanes.get(index)).collect(),
        other => panic!("${name} is {other:?}, not a vector"),
    }
}

fn number(machine: &Machine, name: &str) -> f64 {
    match global(machine, name) {
        Value::Num(n) => n,
        other => panic!("${name} is {other:?}, not a number"),
    }
}

fn error_of(source: &str) -> String {
    run(source, false).err().expect("the program should fail")
}

#[test]
fn arithmetic_broadcast_and_negation() {
    let machine = run(
        r#"
$a $[f32x4] = simd::f32x4(->x:1, ->y:2, ->z:3, ->w:4)
$b $[f32x4] = simd::splat_f32x4(->value:2)
$sum = $a + $b
$diff = $a - $b
$prod = $a * $b
$quot = $a / $b
$scaled = $a * 0.5
$flipped = 10 - $a
$negated = -$a
$ints $[i32x4] = simd::i32x4(->x:1, ->y:2, ->z:3, ->w:4)
$wrapped = $ints * simd::splat_i32x4(->value:2147483647) + $ints
$by_zero = $a / 0
"#,
        false,
    )
    .unwrap();
    assert_eq!(lanes(&machine, "sum"), [3.0, 4.0, 5.0, 6.0]);
    assert_eq!(lanes(&machine, "diff"), [-1.0, 0.0, 1.0, 2.0]);
    assert_eq!(lanes(&machine, "prod"), [2.0, 4.0, 6.0, 8.0]);
    assert_eq!(lanes(&machine, "quot"), [0.5, 1.0, 1.5, 2.0]);
    assert_eq!(lanes(&machine, "scaled"), [0.5, 1.0, 1.5, 2.0]);
    assert_eq!(lanes(&machine, "flipped"), [9.0, 8.0, 7.0, 6.0]);
    assert_eq!(lanes(&machine, "negated"), [-1.0, -2.0, -3.0, -4.0]);
    assert_eq!(lanes(&machine, "wrapped"), [-2147483648.0, 0.0, -2147483648.0, 0.0]);
    assert!(lanes(&machine, "by_zero").iter().all(|lane| lane.is_infinite()));
}

#[test]
fn reductions_shuffles_and_selects() {
    let machine = run(
        r#"
$a $[f32x4] = simd::f32x4(->x:1, ->y:2, ->z:3, ->w:4)
$b $[f32x4] = simd::f32x4(->x:4, ->y:1, ->z:3, ->w:0)
$dot = simd::dot(->a:$a, ->b:$b)
$sum = simd::sum(->vector:$a)
$reversed = simd::shuffle(->vector:$a, ->mask:27)
$broadcast = simd::shuffle(->vector:$a, ->mask:170)
$mask = simd::lt(->a:$a, ->b:$b)
$picked = simd::select(->mask:$mask, ->yes:$a, ->no:$b)
$low = simd::min(->a:$a, ->b:$b)
$high = simd::max(->a:$a, ->b:$b)
$root = simd::sqrt(->vector:simd::abs(->vector:-$a))
$third = simd::lane(->vector:$a, ->index:2)
$swapped = simd::with_lane(->vector:$a, ->index:0, ->value:9)
$ints = simd::to_i32x4(->vector:$a * 1.9)
$back = simd::to_f32x4(->vector:$ints)
$bits = simd::band(->a:$ints, ->b:simd::splat_i32x4(->value:1))
$shifted = simd::shl(->vector:$ints, ->bits:3)
$right = simd::shr(->vector:simd::splat_i32x4(->value:-16), ->bits:2)
"#,
        false,
    )
    .unwrap();
    assert_eq!(number(&machine, "dot"), 4.0 + 2.0 + 9.0);
    assert_eq!(number(&machine, "sum"), 10.0);
    assert_eq!(lanes(&machine, "reversed"), [4.0, 3.0, 2.0, 1.0]);
    assert_eq!(lanes(&machine, "broadcast"), [3.0; 4]);
    assert_eq!(lanes(&machine, "mask"), [-1.0, 0.0, 0.0, 0.0]);
    assert_eq!(lanes(&machine, "picked"), [1.0, 1.0, 3.0, 0.0]);
    assert_eq!(lanes(&machine, "low"), [1.0, 1.0, 3.0, 0.0]);
    assert_eq!(lanes(&machine, "high"), [4.0, 2.0, 3.0, 4.0]);
    assert_eq!(lanes(&machine, "root"), [1.0, 2f32.sqrt() as f64, 3f32.sqrt() as f64, 2.0]);
    assert_eq!(number(&machine, "third"), 3.0);
    assert_eq!(lanes(&machine, "swapped"), [9.0, 2.0, 3.0, 4.0]);
    assert_eq!(lanes(&machine, "ints"), [1.0, 3.0, 5.0, 7.0]);
    assert_eq!(lanes(&machine, "back"), [1.0, 3.0, 5.0, 7.0]);
    assert_eq!(lanes(&machine, "bits"), [1.0; 4]);
    assert_eq!(lanes(&machine, "shifted"), [8.0, 24.0, 40.0, 56.0]);
    assert_eq!(lanes(&machine, "right"), [-4.0; 4]);
}

#[test]
fn eight_lane_vectors_are_two_halves() {
    let machine = run(
        r#"
$low $[f32x4] = simd::f32x4(->x:1, ->y:2, ->z:3, ->w:4)
$high $[f32x4] = simd::f32x4(->x:5, ->y:6, ->z:7, ->w:8)
$wide $[f32x8] = simd::f32x8(->low:$low, ->high:$high)
$doubled = $wide + $wide
$total = simd::sum(->vector:$doubled)
$top = simd::high(->vector:$doubled)
$spread $[f32x8] = simd::splat_f32x8(->value:1.5)
$product = $wide * $spread
"#,
        false,
    )
    .unwrap();
    assert_eq!(number(&machine, "total"), 72.0);
    assert_eq!(lanes(&machine, "top"), [10.0, 12.0, 14.0, 16.0]);
    assert_eq!(lanes(&machine, "product"), [1.5, 3.0, 4.5, 6.0, 7.5, 9.0, 10.5, 12.0]);
}

#[test]
fn blocks_load_and_store_without_alignment() {
    let machine = run(
        r#"
$m $[raw::Block] >> raw::alloc(->bytes:40)
raw::store(->block:$m, ->offset:4, ->type:"f32", ->value:1.5)
raw::store(->block:$m, ->offset:8, ->type:"f32", ->value:2.5)
raw::store(->block:$m, ->offset:12, ->type:"f32", ->value:3.5)
raw::store(->block:$m, ->offset:16, ->type:"f32", ->value:4.5)
$loaded = simd::load_f32x4(->block:$m, ->offset:4)
simd::store(->block:$m, ->offset:20, ->vector:$loaded * 2)
$last = raw::load(->block:$m, ->offset:32, ->type:"f32")
$wide = simd::load_f32x8(->block:$m, ->offset:4)
raw::free(move $m)
"#,
        false,
    )
    .unwrap();
    assert_eq!(lanes(&machine, "loaded"), [1.5, 2.5, 3.5, 4.5]);
    assert_eq!(number(&machine, "last"), 9.0);
    assert_eq!(lanes(&machine, "wide")[..4], [1.5, 2.5, 3.5, 4.5]);
}

#[test]
fn runtime_errors_name_the_problem() {
    let reach = |tail: &str| error_of(&format!("$a $[f32x4] = simd::f32x4(->x:1, ->y:2, ->z:3, ->w:4)\n{tail}\n"));
    assert!(reach("$x = simd::lane(->vector:$a, ->index:4)").contains("outside 0..4"));
    assert!(reach("$x = simd::shuffle(->vector:$a, ->mask:256)").contains("0 to 255"));
    assert!(reach("$x = simd::i32x4(->x:1.5, ->y:0, ->z:0, ->w:0)").contains("whole number"));
    assert!(reach("$m $[raw::Block] >> raw::alloc(->bytes:8)\n$x = simd::load_f32x4(->block:$m, ->offset:0)").contains("8 bytes"));
    assert!(reach("$m $[raw::Block] >> raw::alloc(->bytes:16)\n$x = simd::load_f32x4(->block:$m, ->offset:1)").contains("1..17"));
    assert!(reach("$m $[raw::Block] >> raw::alloc(->bytes:16)\n$x = simd::load_f32x4(->block:$m, ->offset:-1)").contains("non-negative"));
    assert!(reach("$x = simd::shl(->vector:simd::splat_i32x4(->value:1), ->bits:32)").contains("0 to 31"));
}

#[test]
fn type_errors_are_caught_before_running() {
    let (codes, _) = build("$a $[f32x4] = simd::splat_f32x4(->value:1)\n$b $[i32x4] = simd::splat_i32x4(->value:1)\n$c = $a + $b\n");
    assert!(codes.contains(&"E0301".to_string()), "{codes:?}");
    let (codes, _) = build("$b $[i32x4] = simd::splat_i32x4(->value:1)\n$c = $b / $b\n");
    assert!(codes.contains(&"E0301".to_string()), "{codes:?}");
    let (codes, _) = build("$a $[f32x4] = simd::splat_f32x4(->value:1)\n$c = $a + \"text\"\n");
    assert!(codes.contains(&"E0301".to_string()), "{codes:?}");
    let (codes, _) = build("$a $[f32x4] = 3\n");
    assert!(!codes.is_empty());
    let (codes, _) = build("$a $[f32x4] = simd::splat_f32x4(->value:1)\n$c = $a < $a\n");
    assert!(codes.contains(&"E0301".to_string()), "{codes:?}");
}

#[test]
fn bytecode_round_trip_keeps_vector_types() {
    let (codes, program) = build("def twice($v $[f32x4]) -> $[f32x4] :: {\n    return $v * 2\n}\n$r = twice(simd::splat_f32x4(->value:2))\n");
    assert!(codes.is_empty(), "{codes:?}");
    let bytes = fabric::codec::encode(&program.unwrap(), None);
    let program = fabric::codec::decode(&bytes).expect("decodes");
    let mut machine = Machine::new(std::env::temp_dir(), Box::new(SharedBuf::new()));
    machine.run_main(&program.program).unwrap();
    assert_eq!(lanes(&machine, "r"), [4.0; 4]);
}

#[test]
fn lanes_have_the_documented_sum_order() {
    let lanes = Lanes::F32x4([1.0e8, 1.0, -1.0e8, 1.0]);
    let machine = run(
        "$v $[f32x4] = simd::f32x4(->x:100000000, ->y:1, ->z:-100000000, ->w:1)\n$s = simd::sum(->vector:$v)\n",
        false,
    )
    .unwrap();
    let expected = (lanes.get(0) as f32 + lanes.get(1) as f32) + (lanes.get(2) as f32 + lanes.get(3) as f32);
    assert_eq!(number(&machine, "s"), f64::from(expected));
}

#[cfg(feature = "jit")]
mod native {
    use super::*;

    fn compiled(machine: &Machine, name: &str) -> bool {
        machine
            .native_report()
            .and_then(|report| report.iter().find(|(function, _)| &**function == name))
            .is_some_and(|(_, status)| status.is_ok())
    }

    fn reason(machine: &Machine, name: &str) -> String {
        machine
            .native_report()
            .and_then(|report| report.iter().find(|(function, _)| &**function == name))
            .and_then(|(_, status)| status.as_ref().err().cloned())
            .unwrap_or_default()
    }

    fn agree(source: &str, functions: &[&str], vectors: &[&str], numbers: &[&str]) {
        let vm = run(source, false).unwrap();
        let native = run(source, true).unwrap();
        assert!(native.native_error.is_none(), "{:?}", native.native_error);
        for function in functions {
            assert!(compiled(&native, function), "{function} was not compiled: {:?}", native.native_report());
        }
        for name in vectors {
            let (a, b) = (lanes(&vm, name), lanes(&native, name));
            assert_eq!(a.iter().map(|x| (*x as f32).to_bits()).collect::<Vec<_>>(), b.iter().map(|x| (*x as f32).to_bits()).collect::<Vec<_>>(), "${name}: {a:?} vs {b:?}");
        }
        for name in numbers {
            assert_eq!(number(&vm, name).to_bits(), number(&native, name).to_bits(), "${name}");
        }
    }

    #[test]
    fn float_arithmetic_matches_the_vm_bit_for_bit() {
        agree(
            r#"
def blend($a $[f32x4], $b $[f32x4], $t $[number]) -> $[f32x4] :: {
    return $a + ($b - $a) * $t
}

def scaled($a $[f32x4]) -> $[f32x4] :: {
    return 3 * $a / 7 - -$a
}

def accumulate($n $[number]) -> $[f32x4] :: {
    $v $[f32x4] = simd::f32x4(->x:0.1, ->y:0.2, ->z:0.3, ->w:0.4)
    $step $[f32x4] = simd::f32x4(->x:1.1, ->y:2.2, ->z:3.3, ->w:4.4)
    $i = 0
    while $i < $n :: {
        $v += $step * $v + 0.01
        $v = $v / 1.5
        $i++
    }
    return $v
}

$a $[f32x4] = simd::f32x4(->x:1.25, ->y:-2.5, ->z:3.75, ->w:1e30)
$b $[f32x4] = simd::f32x4(->x:7.5, ->y:0.1, ->z:-9, ->w:3e30)
$r1 = blend($a, $b, 0.3)
$r2 = scaled($a)
$r3 = accumulate(25)
$r4 = $a / simd::splat_f32x4(->value:0)
"#,
            &["blend", "scaled", "accumulate"],
            &["r1", "r2", "r3", "r4"],
            &[],
        );
    }

    #[test]
    fn reductions_follow_the_same_order() {
        agree(
            r#"
def tree($v $[f32x4]) -> $[number] :: {
    return simd::sum(->vector:$v)
}

def dot($a $[f32x4], $b $[f32x4]) -> $[number] :: {
    return simd::dot(->a:$a, ->b:$b)
}

def whole($v $[i32x4]) -> $[number] :: {
    return simd::sum(->vector:$v)
}

def pick($v $[f32x4]) -> $[number] :: {
    return simd::lane(->vector:$v, ->index:3) - simd::lane(->vector:$v, ->index:1)
}

$v $[f32x4] = simd::f32x4(->x:100000000, ->y:1, ->z:-100000000, ->w:1)
$s1 = tree($v)
$s2 = dot($v, $v)
$s3 = whole(simd::i32x4(->x:2147483647, ->y:2147483647, ->z:5, ->w:-3))
$s4 = pick(simd::f32x4(->x:0, ->y:0.1, ->z:0, ->w:0.3))
"#,
            &["tree", "dot", "whole", "pick"],
            &[],
            &["s1", "s2", "s3", "s4"],
        );
    }

    #[test]
    fn shuffles_selects_and_comparisons_match() {
        let mut masks = String::new();
        let mut calls = String::new();
        let mut names = Vec::new();
        for mask in [0, 27, 57, 85, 170, 201, 210, 228, 255] {
            masks.push_str(&format!("def shuffle_{mask}($v $[f32x4]) -> $[f32x4] :: {{\n    return simd::shuffle(->vector:$v, ->mask:{mask})\n}}\n\n"));
            calls.push_str(&format!("$s{mask} = shuffle_{mask}($v)\n"));
            names.push(format!("s{mask}"));
        }
        let source = format!(
            r#"
{masks}
def clamp_to($a $[f32x4], $b $[f32x4]) -> $[f32x4] :: {{
    $m = simd::gt(->a:$a, ->b:$b)
    return simd::select(->mask:$m, ->yes:$b, ->no:$a)
}}

def all_compares($a $[f32x4], $b $[f32x4]) -> $[i32x4] :: {{
    $m1 = simd::lt(->a:$a, ->b:$b)
    $m2 = simd::le(->a:$a, ->b:$b)
    $m3 = simd::eq(->a:$a, ->b:$b)
    $m4 = simd::ge(->a:$a, ->b:$b)
    return simd::bxor(->a:simd::band(->a:$m1, ->b:$m2), ->b:simd::shl(->vector:simd::bor(->a:$m3, ->b:$m4), ->bits:1))
}}

def extremes($a $[f32x4], $b $[f32x4]) -> $[f32x4] :: {{
    return simd::min(->a:$a, ->b:$b) * simd::max(->a:simd::abs(->vector:$a), ->b:$b)
}}

def integers($a $[i32x4], $b $[i32x4]) -> $[i32x4] :: {{
    $m = simd::gt(->a:$a, ->b:$b)
    return simd::select(->mask:$m, ->yes:simd::min(->a:$a, ->b:$b) * $b, ->no:simd::abs(->vector:simd::max(->a:$a, ->b:$b)) - $a)
}}

def converted($a $[f32x4]) -> $[f32x4] :: {{
    return simd::to_f32x4(->vector:simd::to_i32x4(->vector:$a * 100))
}}

def root($a $[f32x4]) -> $[f32x4] :: {{
    return simd::sqrt(->vector:simd::abs(->vector:$a))
}}

$v $[f32x4] = simd::f32x4(->x:1.5, ->y:-2.5, ->z:3.5, ->w:-4.5)
$w $[f32x4] = simd::f32x4(->x:1.5, ->y:3, ->z:-3.5, ->w:-9)
{calls}
$c1 = clamp_to($v, $w)
$c2 = extremes($v, $w)
$c3 = integers(simd::i32x4(->x:5, ->y:-6, ->z:7, ->w:-2147483648), simd::i32x4(->x:4, ->y:-9, ->z:70, ->w:1))
$c4 = all_compares($v, $w)
$c5 = converted($v * 1.37)
$c6 = root($v)
"#
        );
        let mut vectors: Vec<&str> = names.iter().map(String::as_str).collect();
        vectors.extend(["c1", "c2", "c3", "c4", "c5", "c6"]);
        agree(&source, &["clamp_to", "all_compares", "extremes", "integers", "converted", "root", "shuffle_27", "shuffle_228"], &vectors, &[]);
    }

    #[test]
    fn integer_loops_wrap_like_the_vm() {
        agree(
            r#"
def churn($n $[number]) -> $[i32x4] :: {
    $v $[i32x4] = simd::i32x4(->x:1, ->y:2, ->z:3, ->w:4)
    $i = 0
    while $i < $n :: {
        $v = $v * simd::splat_i32x4(->value:1103515245) + simd::shl(->vector:$v, ->bits:3)
        $v = simd::bxor(->a:$v, ->b:simd::shr(->vector:$v, ->bits:5))
        $i++
    }
    return -$v
}

$r = churn(500)
"#,
            &["churn"],
            &["r"],
            &[],
        );
    }

    #[test]
    fn scalar_and_vector_helpers_mix() {
        agree(
            r#"
def length($v $[f32x4]) -> $[number] :: {
    return calc::sqrt(->value:simd::dot(->a:$v, ->b:$v))
}

def unit($v $[f32x4]) -> $[f32x4] :: {
    $len = length($v)
    if $len == 0 :: {
        return simd::splat_f32x4(->value:0)
    }
    return $v / $len
}

def floor_sum($v $[f32x4]) -> $[number] :: {
    return calc::floor(->value:simd::lane(->vector:$v, ->index:0)) + calc::ceil(->value:simd::lane(->vector:$v, ->index:1)) + calc::abs(->value:simd::lane(->vector:$v, ->index:2))
}

$u = unit(simd::f32x4(->x:3, ->y:4, ->z:0, ->w:12))
$z = unit(simd::splat_f32x4(->value:0))
$f = floor_sum(simd::f32x4(->x:1.7, ->y:1.2, ->z:-2.5, ->w:0))
"#,
            &["length", "unit", "floor_sum"],
            &["u", "z"],
            &["f"],
        );
    }

    #[test]
    fn unusual_shapes_go_through_the_generic_native_call() {
        let source = r#"
def dynamic($v $[f32x4], $i $[number]) -> $[number] :: {
    return simd::lane(->vector:$v, ->index:$i)
}

def wide($v $[f32x8]) -> $[number] :: {
    return simd::sum(->vector:$v)
}

def fractional($x $[number]) -> $[i32x4] :: {
    return simd::splat_i32x4(->value:$x)
}

$v $[f32x4] = simd::f32x4(->x:1, ->y:2, ->z:3, ->w:4)
$a = dynamic($v, 2)
$b = wide(simd::splat_f32x8(->value:2))
$c = fractional(7)
"#;
        let native = run(source, true).unwrap();
        for name in ["dynamic", "wide"] {
            assert!(compiled(&native, name), "{name} should compile: {:?}", native.native_report());
        }
        assert!(!compiled(&native, "fractional"));
        assert_eq!(number(&native, "a"), 3.0);
        assert_eq!(number(&native, "b"), 16.0);
        assert_eq!(lanes(&native, "c"), [7.0; 4]);
    }

    #[test]
    fn a_native_function_returns_a_vector_to_the_vm() {
        let source = "def twice($v $[f32x4]) -> $[f32x4] :: {\n    return $v + $v\n}\n$r = twice(simd::f32x4(->x:1, ->y:2, ->z:3, ->w:4))\n$s = simd::sum(->vector:twice($r))\n";
        let native = run(source, true).unwrap();
        assert!(compiled(&native, "twice"));
        assert_eq!(lanes(&native, "r"), [2.0, 4.0, 6.0, 8.0]);
        assert_eq!(number(&native, "s"), 40.0);
    }
}
