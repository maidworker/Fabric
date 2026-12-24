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




#[test]
fn rand_is_deterministic_and_bounded() {
    let machine = run(
        r#"
$a $[rand::Gen] >> rand::seed(->seed:7)
$b $[rand::Gen] >> rand::seed(->seed:7)
$c $[rand::Gen] >> rand::seed(->seed:7, ->algo:"pcg")
$same = 1
$i = 0
while $i < 100 :: {
    if rand::bits(->gen:$a) !~ rand::bits(->gen:$b) :: {
        $same = 0
    }
    $i += 1
}
$in = 1
$k = 0
while $k < 500 :: {
    $v = rand::int(->gen:$c, ->low:3, ->high:5)
    if $v < 3 or $v > 5 :: {
        $in = 0
    }
    $k += 1
}
$u = rand::uuid(->gen:$a)
$n = rand::perlin2(->x:0.5, ->y:0.5, ->seed:1)
$n2 = rand::perlin2(->x:0.5, ->y:0.5, ->seed:1)
$flat = rand::perlin2(->x:3, ->y:4, ->seed:9)
"#,
        false,
    )
    .unwrap();
    assert_eq!(number(&machine, "same"), 1.0);
    assert_eq!(number(&machine, "in"), 1.0);
    assert_eq!(number(&machine, "n"), number(&machine, "n2"));
    assert_eq!(number(&machine, "flat"), 0.0);
    let uuid = text(&machine, "u");
    assert_eq!(uuid.len(), 36);
    assert_eq!(&uuid[14..15], "4");
}

#[test]
fn trace_with_manual_clock_is_exact() {
    let machine = run(
        r#"
trace::clock(->mode:"manual")
trace::enter(->name:"update")
trace::advance(->micros:100)
trace::enter(->name:"physics")
trace::advance(->micros:300)
trace::leave()
trace::advance(->micros:50)
trace::leave()
trace::count(->name:"draws", ->amount:3)
trace::budget(->name:"update", ->micros:400)
trace::frame()
$flame = trace::flame()
$total = trace::micros(->name:"update")
$over = trace::exceeded(->name:"update")
$draws = trace::counter(->name:"draws")
"#,
        false,
    )
    .unwrap();
    assert_eq!(text(&machine, "flame"), "update 150\nupdate;physics 300\n");
    assert_eq!(number(&machine, "draws"), 3.0);
    assert_eq!(number(&machine, "total"), 450.0);
    assert_eq!(global(&machine, "over"), Value::Bool(true));
}

#[test]
fn atlas_archives_buffers_and_frames() {
    let machine = run(
        r#"
$src $[raw::Block] >> raw::alloc(->bytes:8)
raw::store(->block:$src, ->offset:0, ->type:"u32", ->value:305419896)
raw::store(->block:$src, ->offset:4, ->type:"u32", ->value:99)
$pack $[atlas::Archive] >> atlas::pack()
atlas::add(->archive:$pack, ->name:"a.bin", ->block:$src, ->offset:0, ->length:4)
atlas::add(->archive:$pack, ->name:"b.bin", ->block:$src, ->offset:4, ->length:4)
$image $[raw::Block] >> atlas::finish(->archive:$pack)
$open $[atlas::Archive] >> atlas::open(->block:$image)
$count = atlas::count(->archive:$open)
$index = atlas::find(->archive:$open, ->name:"b.bin")
$view $[raw::Block] >> atlas::view(->archive:$open, ->index:$index)
$second = raw::load(->block:$view, ->offset:0, ->type:"u32")
$ok = atlas::verify(->archive:$open)
$missing = atlas::find(->archive:$open, ->name:"nope")

$buf $[atlas::Buffer] >> atlas::buffer()
atlas::put(->buffer:$buf, ->type:"u16", ->value:513, ->endian:"big")
atlas::put(->buffer:$buf, ->type:"zigzag", ->value:-300)
atlas::put(->buffer:$buf, ->type:"f32", ->value:1.5)
atlas::put_text(->buffer:$buf, ->text:"héllo")
atlas::seek(->buffer:$buf, ->position:0)
$u16 = atlas::get(->buffer:$buf, ->type:"u16", ->endian:"big")
$zig = atlas::get(->buffer:$buf, ->type:"zigzag")
$f = atlas::get(->buffer:$buf, ->type:"f32")
$t = atlas::get_text(->buffer:$buf)

$net $[atlas::Buffer] >> atlas::buffer()
$mark = atlas::frame_begin(->buffer:$net)
atlas::put(->buffer:$net, ->type:"u32", ->value:777)
atlas::frame_end(->buffer:$net, ->mark:$mark)
atlas::seek(->buffer:$net, ->position:0)
$ready = atlas::frame_ready(->buffer:$net)
$payload $[raw::Block] >> atlas::frame_take(->buffer:$net)
$framed = raw::load(->block:$payload, ->offset:0, ->type:"u32")
$empty = atlas::frame_ready(->buffer:$net)
"#,
        false,
    )
    .unwrap();
    assert_eq!(number(&machine, "count"), 2.0);
    assert_eq!(number(&machine, "index"), 1.0);
    assert_eq!(number(&machine, "second"), 99.0);
    assert_eq!(number(&machine, "missing"), -1.0);
    assert_eq!(number(&machine, "u16"), 513.0);
    assert_eq!(number(&machine, "zig"), -300.0);
    assert_eq!(number(&machine, "f"), 1.5);
    assert_eq!(text(&machine, "t"), "héllo");
    assert_eq!(number(&machine, "ready"), 4.0);
    assert_eq!(number(&machine, "framed"), 777.0);
    assert_eq!(number(&machine, "empty"), -1.0);
}

#[test]
fn rack_tables_entities_and_kernels() {
    let machine = run(
        r#"
$t $[rack::Rack] >> rack::table(->columns:"x:f32, vx:f32, pos:f32x4, hp:i32", ->capacity:2)
$a = rack::spawn(->rack:$t)
$b = rack::spawn(->rack:$t)
$c = rack::spawn(->rack:$t)
rack::set(->rack:$t, ->column:"x", ->entity:$a, ->value:1)
rack::set(->rack:$t, ->column:"x", ->entity:$b, ->value:2)
rack::set(->rack:$t, ->column:"x", ->entity:$c, ->value:3)
rack::fill(->rack:$t, ->column:"vx", ->value:10)
rack::combine(->rack:$t, ->target:"x", ->source:"vx", ->op:"add", ->scale:0.5)
$xb = rack::get(->rack:$t, ->column:"x", ->entity:$b)
$total = rack::sum(->rack:$t, ->column:"x")
rack::despawn(->rack:$t, ->entity:$a)
$alive_a = rack::alive(->rack:$t, ->entity:$a)
$count = rack::count(->rack:$t)
$xc = rack::get(->rack:$t, ->column:"x", ->entity:$c)
$row_c = rack::row(->rack:$t, ->entity:$c)
$d = rack::spawn(->rack:$t)
$stale = rack::alive(->rack:$t, ->entity:$a)
rack::set(->rack:$t, ->column:"pos", ->entity:$d, ->value:simd::f32x4(->x:1, ->y:2, ->z:3, ->w:4))
$col $[raw::Block] >> rack::column(->rack:$t, ->name:"pos")
$row_d = rack::row(->rack:$t, ->entity:$d)
$lane = simd::lane(->vector:simd::load_f32x4(->block:$col, ->offset:$row_d * 16), ->index:2)
rack::set(->rack:$t, ->column:"x", ->entity:$d, ->value:-5)
rack::sort(->rack:$t, ->column:"x")
$first = rack::get(->rack:$t, ->column:"x", ->entity:rack::entity(->rack:$t, ->row:0))
"#,
        false,
    )
    .unwrap();
    assert_eq!(number(&machine, "xb"), 7.0);
    assert_eq!(number(&machine, "total"), 21.0);
    assert_eq!(global(&machine, "alive_a"), Value::Bool(false));
    assert_eq!(number(&machine, "count"), 2.0);
    assert_eq!(number(&machine, "xc"), 8.0);
    assert_eq!(number(&machine, "row_c"), 0.0);
    assert_eq!(global(&machine, "stale"), Value::Bool(false));
    assert_eq!(number(&machine, "lane"), 3.0);
    assert_eq!(number(&machine, "first"), -5.0);
}

#[test]
fn track_mixes_pans_and_round_trips_wav() {
    let machine = run(
        r#"
$tone $[track::Sound] >> track::tone(->wave:"square", ->frequency:441, ->seconds:0.1, ->rate:44100)
$mixer $[track::Mixer] >> track::mixer(->rate:44100)
$frames = track::sound_frames(->sound:$tone)
$voice = track::play(->mixer:$mixer, ->sound:$tone, ->volume:0.5, ->pan:-1)
$out $[raw::Block] >> raw::alloc(->bytes:512 * 8)
$wrote = track::mix(->mixer:$mixer, ->block:$out, ->offset:0, ->frames:512)
$left = raw::load(->block:$out, ->offset:0, ->type:"f32")
$right = raw::load(->block:$out, ->offset:4, ->type:"f32")
$still = track::playing(->mixer:$mixer, ->voice:$voice)
$wav $[raw::Block] >> track::wav(->block:$out, ->offset:0, ->frames:512)
$decoded $[track::Sound] >> track::decode_wav(->block:$wav)
$back = track::sound_frames(->sound:$decoded)
$chan = track::sound_channels(->sound:$decoded)
$null $[track::Output] >> track::output(->backend:"null")
track::submit(->output:$null, ->block:$out, ->offset:0, ->frames:512)
$sent = track::output_frames(->output:$null)
track::stop(->mixer:$mixer, ->voice:$voice)
$far = track::play(->mixer:$mixer, ->sound:$tone, ->volume:1)
track::spatial(->mixer:$mixer, ->voice:$far, ->x:10, ->y:0, ->reference:1, ->rolloff:1)
$out2 $[raw::Block] >> raw::alloc(->bytes:16 * 8)
track::mix(->mixer:$mixer, ->block:$out2, ->offset:0, ->frames:16)
$gl = raw::load(->block:$out2, ->offset:0, ->type:"f32")
$gr = raw::load(->block:$out2, ->offset:4, ->type:"f32")
"#,
        false,
    )
    .unwrap();
    assert_eq!(number(&machine, "frames"), 4410.0);
    assert_eq!(number(&machine, "wrote"), 512.0);
    assert!((number(&machine, "left") - 0.5).abs() < 1e-6);
    assert!(number(&machine, "right").abs() < 1e-6);
    assert_eq!(global(&machine, "still"), Value::Bool(true));
    assert_eq!(number(&machine, "back"), 512.0);
    assert_eq!(number(&machine, "chan"), 2.0);
    assert_eq!(number(&machine, "sent"), 512.0);
    assert!(number(&machine, "gr").abs() > 0.05 && number(&machine, "gr").abs() < 0.2);
    assert!(number(&machine, "gl").abs() < number(&machine, "gr").abs() * 0.001);
}

#[test]
fn cast_runs_cpu_kernels_over_buffers() {
    let machine = run(
        r#"
$dev $[cast::Device] >> cast::device(->backend:"cpu", ->threads:2)
$x $[cast::Buffer] >> cast::buffer(->device:$dev, ->count:4)
$y $[cast::Buffer] >> cast::buffer(->device:$dev, ->count:4)
$z $[cast::Buffer] >> cast::buffer(->device:$dev, ->count:4)
cast::fill(->device:$dev, ->buffer:$x, ->value:3)
cast::fill(->device:$dev, ->buffer:$y, ->value:1)
cast::saxpy(->device:$dev, ->scalar:2, ->x:$x, ->y:$y)
cast::zip(->device:$dev, ->op:"mul", ->a:$x, ->b:$y, ->output:$z)
$sum = cast::reduce(->device:$dev, ->op:"sum", ->input:$z)
$a $[cast::Buffer] >> cast::buffer(->device:$dev, ->count:4)
$b $[cast::Buffer] >> cast::buffer(->device:$dev, ->count:4)
$c $[cast::Buffer] >> cast::buffer(->device:$dev, ->count:4)
$host $[raw::Block] >> raw::alloc(->bytes:16)
raw::store(->block:$host, ->offset:0, ->type:"f32", ->value:1)
raw::store(->block:$host, ->offset:4, ->type:"f32", ->value:2)
raw::store(->block:$host, ->offset:8, ->type:"f32", ->value:3)
raw::store(->block:$host, ->offset:12, ->type:"f32", ->value:4)
cast::upload(->device:$dev, ->buffer:$a, ->block:$host, ->count:4)
cast::upload(->device:$dev, ->buffer:$b, ->block:$host, ->count:4)
cast::matmul(->device:$dev, ->a:$a, ->b:$b, ->output:$c, ->m:2, ->k:2, ->n:2)
cast::download(->device:$dev, ->buffer:$c, ->block:$host)
$c00 = raw::load(->block:$host, ->offset:0, ->type:"f32")
$c11 = raw::load(->block:$host, ->offset:12, ->type:"f32")
"#,
        false,
    )
    .unwrap();
    assert_eq!(number(&machine, "sum"), 4.0 * 3.0 * 7.0);
    assert_eq!(number(&machine, "c00"), 7.0);
    assert_eq!(number(&machine, "c11"), 22.0);
    if let Err(error) = run("$d $[cast::Device] >> cast::device(->backend:\"gpu\")\n", false) {
        assert!(error.contains("no GPU adapter") || error.contains("no GPU support"), "{error}");
    }
}
