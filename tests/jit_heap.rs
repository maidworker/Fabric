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
    assert!(machine.native_error.is_none(), "{:?}", machine.native_error);
    Ok(machine)
}

fn global(machine: &Machine, name: &str) -> Value {
    machine.globals.get(name).unwrap_or_else(|| panic!("no global ${name}")).value.clone()
}

fn global_number(machine: &Machine, name: &str) -> f64 {
    match global(machine, name) {
        Value::Num(n) => n,
        other => panic!("${name} is {other:?}"),
    }
}

fn compiled(machine: &Machine, name: &str) -> bool {
    machine
        .native_report()
        .and_then(|report| report.iter().find(|(function, _)| &**function == name))
        .is_some_and(|(_, status)| status.is_ok())
}

fn agree(source: &str, functions: &[&str], globals: &[&str]) {
    let vm = run(source, false).unwrap();
    let native = run(source, true).unwrap();
    for function in functions {
        assert!(compiled(&native, function), "{function} was not compiled: {:?}", native.native_report());
    }
    for name in globals {
        assert_eq!(global(&vm, name), global(&native, name), "${name}");
    }
}


fn same_error(source: &str) {
    let vm = run(source, false).err().expect("the VM fails");
    let native = run(source, true).err().expect("native fails");
    assert_eq!(vm, native);
}

#[test]
fn strings_compile_and_match_the_vm() {
    let source = r#"
def shout($s $[string]) -> $[string] :: {
    return str::upper(->text:$s) + "!"
}
def pick($n $[number]) -> $[string] :: {
    if $n > 2 :: {
        return "big"
    }
    return "small"
}
def sized($s $[string]) -> $[number] :: {
    return str::length_chars(->text:$s)
}
def glue($n $[number]) -> $[string] :: {
    $acc = ""
    $i = 0
    while $i < $n :: {
        $acc = $acc + str::from_number(->value:$i)
        $i++
    }
    return $acc
}
def label_of($n $[number]) -> $[string] :: {
    $t = "none"
    if $n > 0 :: {
        $t = "some"
    }
    return $t
}
$a = shout("hey")
$b = pick(1)
$c = pick(5)
$d = sized("héllo")
$e = glue(6)
$f = label_of(0)
$g = label_of(3)
$h = shout("a") == "A!"
"#;
    agree(source, &["shout", "pick", "sized", "glue", "label_of"], &["a", "b", "c", "d", "e", "f", "g", "h"]);
}

#[test]
fn records_enums_and_match_compile_and_match_the_vm() {
    let source = r#"
struct Pt :: {
    $x $[number] = 0
    $y $[number] = 0
}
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
    return 0 - 1
}
def make($n $[number]) -> $[Shape] :: {
    if $n == 0 :: {
        return Shape::dot()
    }
    if $n < 5 :: {
        return Shape::circle(->r:$n)
    }
    return Shape::rect(->w:$n, ->h:2)
}
def shift($p $[Pt], $d $[number]) -> $[Pt] :: {
    $q = $p
    $q.x += $d
    $q.y = $q.y + 2 * $d
    return $q
}
def norm($p $[Pt]) -> $[number] :: {
    return $p.x * $p.x + $p.y * $p.y
}
$a = area(make(0))
$b = area(make(3))
$c = area(make(9))
$moved = shift(Pt(->x:1, ->y:2), 3)
$d = norm($moved)
$e = $moved.x
"#;
    agree(source, &["area", "make", "shift", "norm"], &["a", "b", "c", "d", "e"]);
}

#[test]
fn try_and_attempt_compile_and_match_the_vm() {
    let source = r#"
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
def safe($n $[number]) -> $[number] :: {
    $r = attempt str::slice(->text:"abc", ->start:$n, ->stop:99)
    match $r :: {
        ok($v) :: {
            return str::length_chars(->text:$v)
        }
        fail($m) :: {
            return 0 - 1
        }
    }
    return 0
}
def divide($a $[number], $b $[number]) -> $[number] :: {
    return $a // $b
}
def guarded($a $[number], $b $[number]) -> $[number] :: {
    $r = attempt divide($a, $b)
    match $r :: {
        ok($v) :: {
            return $v
        }
        fail($m) :: {
            return 0 - 7
        }
    }
    return 0
}
$a = attempt quarter(8)
$b = attempt quarter(6)
$c = attempt quarter(3)
$d = safe(1)
$e = guarded(9, 3)
$f = guarded(9, 0)
"#;
    agree(source, &["half", "quarter", "guarded"], &["a", "b", "c", "d", "e", "f"]);
}

#[test]
fn closures_compile_and_match_the_vm() {
    let source = r#"
$offset = 10
$add = def ($n) :: {
    return $n + $offset
}
def double($n $[number]) -> $[number] :: {
    return $n * 2
}
$twice = def double
def apply($f $[fn], $n $[number]) -> $[number] :: {
    return $f($n) + $f(->n:1)
}
def build($k $[number]) -> $[fn] :: {
    return def ($n) :: {
        return $n * $k
    }
}
$a = $add(5)
$b = $twice(->n:4)
$c = apply($twice, 7)
$m3 = build(3)
$d = $m3(5)
$e = apply($m3, 2)
"#;
    agree(source, &["double", "apply", "build"], &["a", "b", "c", "d", "e"]);
}

#[test]
fn globals_of_any_type_compile_and_match_the_vm() {
    let source = r#"
$label = "x"
$log = "a"
$count = 0
def touch($n $[number]) -> $[number] :: {
    $label = "y"
    $log = $log + "b"
    $count += $n
    return $n
}
def read_label() -> $[string] :: {
    return $label
}
$r = touch(1)
$s = touch(4)
$t = read_label()
"#;
    agree(source, &["touch", "read_label"], &["label", "log", "count", "r", "s", "t"]);
}

#[test]
fn containers_and_generic_natives_compile_and_match_the_vm() {
    let source = r#"
def fill($n $[number]) -> $[number] :: {
    $l $[list::List] >> list::new()
    $i = 0
    while $i < $n :: {
        list::push(->list:$l, ->value:$i * $i)
        $i++
    }
    $total = 0
    $j = 0
    while $j < list::length(->list:$l) :: {
        $total += list::get(->list:$l, ->index:$j)
        $j++
    }
    list::free(->list:move $l)
    return $total
}
def words($s $[string]) -> $[number] :: {
    return str::find(->text:$s, ->needle:"lo")
}
$a = fill(6)
$b = words("hello")
"#;
    agree(source, &["fill", "words"], &["a", "b"]);
}

#[test]
fn heap_errors_carry_the_same_messages() {
    same_error(
        r#"
def bad($s) -> $[number] :: {
    return $s * 2
}
$x = bad("a")
"#,
    );
    same_error(
        r#"
def need($n $[number]) -> $[number] :: {
    return $n
}
def go($v) :: {
    return need($v)
}
$x = go("text")
"#,
    );
    same_error(
        r#"
struct Pt :: {
    $x $[number] = 0
}
def f($p) -> $[number] :: {
    return $p.z
}
$x = f(Pt(->x:1))
"#,
    );
    same_error(
        r#"
def f($n $[number]) -> $[number] :: {
    $l $[list::List] >> list::new()
    $v = list::get(->list:$l, ->index:3)
    return $n
}
$x = f(1)
"#,
    );
}

#[test]
fn faults_inside_nested_try_regions_recover_like_the_vm() {
    let source = r#"
def boom($n $[number]) -> $[number] :: {
    return 10 // $n
}
def inner($n $[number]) -> $[number] :: {
    $r = attempt boom($n)
    match $r :: {
        ok($v) :: {
            return $v
        }
        fail($m) :: {
            return 0 - 1
        }
    }
    return 0
}
def outer($n $[number]) -> $[number] :: {
    $total = 0
    $i = 0
    while $i < $n :: {
        $total = $total + 5 + inner($i - 2)
        $i++
    }
    return $total
}
def message($n $[number]) -> $[string] :: {
    $r = attempt boom($n)
    match $r :: {
        ok($v) :: {
            return "ok"
        }
        fail($m) :: {
            return $m
        }
    }
    return ""
}
$a = outer(6)
$b = message(0)
$c = message(5)
"#;
    agree(source, &["boom", "inner", "outer", "message"], &["a", "b", "c"]);
}

#[test]
fn try_returns_early_without_disturbing_other_values() {
    let source = r#"
def half($n $[number]) -> $[result] :: {
    if $n % 2 !~ 0 :: {
        return fail("odd " + str::from_number(->value:$n))
    }
    return ok($n / 2)
}
def chain($n $[number]) -> $[result] :: {
    $label = "start"
    $a = try half($n)
    $label = "middle"
    $b = try half($a)
    $c = try half($b)
    return ok($c + str::length_chars(->text:$label))
}
$a = attempt chain(8)
$b = attempt chain(12)
$c = attempt chain(2)
$d = attempt chain(5)
"#;
    agree(source, &["half", "chain"], &["a", "b", "c", "d"]);
}

#[test]
fn closures_that_fail_surface_the_same_errors() {
    same_error(
        r#"
def go($f $[fn], $n $[number]) -> $[number] :: {
    return $f($n)
}
$bad = def ($n) :: {
    return 10 // $n
}
$x = go($bad, 0)
"#,
    );
    let source = r#"
def go($f $[fn], $n $[number]) -> $[number] :: {
    $r = attempt $f($n)
    match $r :: {
        ok($v) :: {
            return $v
        }
        fail($m) :: {
            return 0 - 1
        }
    }
    return 0
}
$bad = def ($n) :: {
    return 10 // $n
}
$a = go($bad, 0)
$b = go($bad, 5)
"#;
    agree(source, &["go"], &["a", "b"]);
}

#[test]
fn recursion_over_strings_and_records_matches() {
    let source = r#"
struct Node :: {
    $depth $[number] = 0
    $tag $[string] = ""
}
def climb($n $[number], $s $[string]) -> $[Node] :: {
    if $n == 0 :: {
        return Node(->depth:0, ->tag:$s)
    }
    $below = climb($n - 1, $s + "x")
    $below.depth += 1
    return $below
}
def untyped_fib($n) :: {
    if $n < 2 :: {
        return $n
    }
    return untyped_fib($n - 1) + untyped_fib($n - 2)
}
$a = climb(12, "")
$b = $a.depth
$c = $a.tag
$d = untyped_fib(18)
"#;
    agree(source, &["climb", "untyped_fib"], &["b", "c", "d"]);
}

#[test]
fn a_fault_keeps_global_handle_writes_made_before_it() {
    let source = r#"
$log = ""
def step($n $[number]) -> $[number] :: {
    $log = $log + "s"
    return 10 // $n
}
$w = attempt step(0)
$after = $log
$w2 = attempt step(2)
$after2 = $log
"#;
    let vm = run(source, false).unwrap();
    let native = run(source, true).unwrap();
    assert!(compiled(&native, "step"));
    for name in ["after", "after2"] {
        assert_eq!(global(&vm, name), global(&native, name), "${name}");
    }
}
