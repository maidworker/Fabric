use fabric::diag::Severity;
use fabric::driver::{compile, Source};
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

fn number(machine: &Machine, name: &str) -> f64 {
    match global(machine, name) {
        Value::Num(n) => n,
        other => panic!("${name} is {other:?}, not a number"),
    }
}

fn text(machine: &Machine, name: &str) -> String {
    match global(machine, name) {
        Value::Text(text) => text.to_string(),
        other => panic!("${name} is {other:?}, not text"),
    }
}

fn codes_of(source: &str) -> Vec<String> {
    build(source).0
}

#[test]
fn structs_construct_read_and_update() {
    let machine = run(
        r#"
struct Point :: {
    $x $[number] = 0
    $y $[number] = 0
}
$p = Point(->x:3, ->y:4)
$q = Point(->y:9)
$sum = $p.x + $p.y
$default_x = $q.x
$p.x = 10
$p.y += 1
$moved = $p.x * 100 + $p.y
$copy = $p
$copy.x = 99
$original = $p.x
"#,
        false,
    )
    .unwrap();
    assert_eq!(number(&machine, "sum"), 7.0);
    assert_eq!(number(&machine, "default_x"), 0.0);
    assert_eq!(number(&machine, "moved"), 1005.0);
    assert_eq!(number(&machine, "original"), 10.0);
}

#[test]
fn nested_structs_and_function_parameters() {
    let machine = run(
        r#"
struct Vec2 :: {
    $x $[number]
    $y $[number]
}
struct Body :: {
    $pos $[Vec2]
    $mass $[number] = 1
}
def energy($b $[Body]) -> $[number] :: {
    return $b.mass * ($b.pos.x * $b.pos.x + $b.pos.y * $b.pos.y)
}
$body = Body(->pos:Vec2(->x:3, ->y:4), ->mass:2)
$e = energy($body)
$body.pos.x = 0
$e2 = energy($body)
"#,
        false,
    )
    .unwrap();
    assert_eq!(number(&machine, "e"), 50.0);
    assert_eq!(number(&machine, "e2"), 32.0);
}

#[test]
fn enums_and_match() {
    let machine = run(
        r#"
enum Shape :: {
    circle($r $[number])
    rect($w $[number], $h $[number])
    dot
}
def area($s $[Shape]) -> $[number] :: {
    match $s :: {
        Shape::circle($r) :: {
            return 3 * $r * $r
        }
        Shape::rect($w, $h) :: {
            return $w * $h
        }
        Shape::dot :: {
            return 0
        }
    }
    return -1
}
$a = area(Shape::circle(->r:2))
$b = area(Shape::rect(->w:3, ->h:5))
$c = area(Shape::dot())
"#,
        false,
    )
    .unwrap();
    assert_eq!(number(&machine, "a"), 12.0);
    assert_eq!(number(&machine, "b"), 15.0);
    assert_eq!(number(&machine, "c"), 0.0);
}

#[test]
fn match_on_literals_and_wildcards() {
    let machine = run(
        r#"
def name($n $[number]) -> $[string] :: {
    match $n :: {
        1 :: {
            return "one"
        }
        2 :: {
            return "two"
        }
        $other :: {
            return "many"
        }
    }
    return ""
}
$a = name(1)
$b = name(2)
$c = name(7)
"#,
        false,
    )
    .unwrap();
    assert_eq!(text(&machine, "a"), "one");
    assert_eq!(text(&machine, "b"), "two");
    assert_eq!(text(&machine, "c"), "many");
}

#[test]
fn missing_variants_are_a_compile_error() {
    let codes = codes_of(
        r#"
enum Light :: {
    red
    green
}
$l = Light::red()
match $l :: {
    Light::red :: {
        $x = 1
    }
}
"#,
    );
    assert_eq!(codes, ["E0430"]);
}

#[test]
fn unknown_types_and_fields_are_compile_errors() {
    assert_eq!(codes_of("def f($p $[Nope]) :: {\n return 1\n}\n"), ["E0420"]);
    assert_eq!(
        codes_of("struct P :: {\n $x $[number]\n}\n$p = P(->x:1)\n$q = $p.z\n"),
        ["E0421"]
    );
}

#[test]
fn results_attempt_and_try() {
    let machine = run(
        r#"
def half($n $[number]) -> $[result] :: {
    if $n % 2 !~ 0 :: {
        return fail("odd")
    }
    return ok($n / 2)
}
def quarter($n $[number]) -> $[result] :: {
    $h = try half($n)
    return half($h)
}
$good = 0
$bad = ""
match quarter(8) :: {
    ok($v) :: {
        $good = $v
    }
    fail($m) :: {
        $bad = $m
    }
}
match quarter(6) :: {
    ok($v) :: {
        $good = -1
    }
    fail($m) :: {
        $bad = $m
    }
}
"#,
        false,
    )
    .unwrap();
    assert_eq!(number(&machine, "good"), 2.0);
    assert_eq!(text(&machine, "bad"), "odd");
}

#[test]
fn attempt_catches_runtime_errors() {
    let machine = run(
        r#"
def boom($n $[number]) :: {
    return 1 / ($n - $n) + raw::load(->block:raw::alloc(->bytes:4), ->offset:100, ->type:"u8")
}
$r = attempt boom(1)
$caught = ""
match $r :: {
    ok($v) :: {
        $caught = "no"
    }
    fail($m) :: {
        $caught = "yes"
    }
}
$after = 5
"#,
        false,
    )
    .unwrap();
    assert_eq!(text(&machine, "caught"), "yes");
    assert_eq!(number(&machine, "after"), 5.0);
}

#[test]
fn unhandled_failure_in_main_is_an_error() {
    let error = run("$x = try fail(\"nope\")\n", false).err().unwrap();
    assert!(error.contains("nope"), "{error}");
}

#[test]
fn closures_capture_by_value_and_take_labels() {
    let machine = run(
        r#"
def apply($f $[fn], $x $[number]) :: {
    return $f($x)
}
def double($n $[number]) :: {
    return $n * 2
}
$offset = 10
$add = def ($n) :: {
    return $n + $offset
}
$offset = 1000
$a = apply($add, 5)
$b = apply(def double, 21)
$sub = def ($a, $b) :: {
    return $a - $b
}
$c = $sub(->b:1, ->a:10)
"#,
        false,
    )
    .unwrap();
    assert_eq!(number(&machine, "a"), 15.0);
    assert_eq!(number(&machine, "b"), 42.0);
    assert_eq!(number(&machine, "c"), 9.0);
}

#[test]
fn records_survive_bytecode_round_trip() {
    let (codes, program) = build("struct P :: {\n $x $[number] = 2\n}\nenum E :: {\n a($v)\n b\n}\n$p = P()\n$e = E::a(->v:$p.x)\n");
    assert!(codes.is_empty(), "{codes:?}");
    let program = program.unwrap();
    let bytes = fabric::codec::encode(&program, None);
    let decoded = fabric::codec::decode(&bytes).unwrap();
    let mut machine = Machine::new(std::env::temp_dir(), Box::new(SharedBuf::new()));
    machine.run_main(&decoded.program).unwrap();
    assert!(matches!(global(&machine, "e"), Value::Variant(_)));
}

const LAYOUT: &str = r#"
struct Particle :: {
    $id $[u8]
    $mass $[f32]
    $pos $[f32x4]
    $tick $[i64]
}
$size = Particle::sizeof()
$align = Particle::alignof()
$pos_at = Particle::offset_pos()
$block $[raw::Block] >> raw::alloc(->bytes:Particle::sizeof() * 2)
Particle::set_mass($block, Particle::sizeof(), 2.5)
Particle::store($block, 0, Particle(->id:7, ->mass:1.5, ->pos:simd::f32x4(->x:1, ->y:2, ->z:3, ->w:4), ->tick:123456))
$p = Particle::load($block, 0)
$id = $p.id
$mass = $p.mass
$tick = $p.tick
$second = Particle::get_mass($block, Particle::sizeof())
$y = simd::lane(->vector:$p.pos, ->index:1)
"#;

#[test]
fn struct_layout_helpers_round_trip_through_blocks() {
    for native in [false, true] {
        let machine = run(LAYOUT, native).unwrap();
        assert_eq!(number(&machine, "size"), 48.0);
        assert_eq!(number(&machine, "align"), 16.0);
        assert_eq!(number(&machine, "pos_at"), 16.0);
        assert_eq!(number(&machine, "id"), 7.0);
        assert_eq!(number(&machine, "mass"), 1.5);
        assert_eq!(number(&machine, "tick"), 123456.0);
        assert_eq!(number(&machine, "second"), 2.5);
        assert_eq!(number(&machine, "y"), 2.0);
    }
}
