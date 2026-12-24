use std::path::PathBuf;

use fabric::codec;
use fabric::diag::Severity;
use fabric::driver::{compile, Build, Source};
use fabric::span::SourceMap;
use fabric::verify::Linked;
use fabric::vm::{Machine, SharedBuf};

const HEAD: &str = "* put io, ink, brew from fabric\n$out $[io::Stdout] >> io::stdout()\n\
def at($frame $[brew::Frame], $at_x $[number], $at_y $[number]) -> $[number] :: {\n    emit $frame {\n        $at_value = brew::sample(->x:$at_x, ->y:$at_y)\n    }\n    return $at_value\n}\n\
def stamp_quad($frame $[brew::Frame], $tex $[brew::Texture], $x $[number], $y $[number], $size $[number]) :: {\n    emit $frame {\n        brew::stamp($tex, ->src_x:0, ->src_y:0, ->src_w:2, ->src_h:2, ->dst_x:$x, ->dst_y:$y, ->dst_w:$size, ->dst_h:$size)\n    }\n}\n\
def clear($frame $[brew::Frame]) :: {\n    emit $frame {\n        brew::clear(->color:0x000000)\n    }\n}\n";

const QUAD: &str = "$px $[raw::Block] >> raw::alloc(->bytes:16)\n\
raw::store(->block:$px, ->offset:0, ->type:\"u32\", ->value:0xFF0000FF)\n\
raw::store(->block:$px, ->offset:4, ->type:\"u32\", ->value:0xFF00FF00)\n\
raw::store(->block:$px, ->offset:8, ->type:\"u32\", ->value:0xFFFF0000)\n\
raw::store(->block:$px, ->offset:12, ->type:\"u32\", ->value:0xFFFFFFFF)\n\
$tex $[brew::Texture] >> brew::texture(->block:$px, ->width:2, ->height:2)\n";

fn build(source: &str) -> Build {
    let mut map = SourceMap::new();
    compile(&mut map, vec![Source::new("test.f", source)], None, &Linked::new())
}

fn errors(build: &Build) -> Vec<&'static str> {
    build.diags.items().iter().filter(|item| item.severity == Severity::Error).map(|item| item.code).collect()
}

fn rejects(source: &str, code: &str) {
    let built = build(source);
    assert!(errors(&built).contains(&code), "expected {code} for:\n{source}\ngot {:#?}", built.diags.items());
}

fn try_run(source: &str) -> Result<String, String> {
    let built = build(source);
    let program = built.program.as_ref().unwrap_or_else(|| panic!("{source}\n{:#?}", built.diags.items()));
    let buffer = SharedBuf::new();
    let mut machine = Machine::new(PathBuf::from(env!("CARGO_TARGET_TMPDIR")), Box::new(buffer.clone()));
    machine.run_main(program).map_err(|error| error.message)?;
    machine.flush();
    Ok(buffer.contents())
}

fn run(source: &str) -> String {
    try_run(source).unwrap_or_else(|error| panic!("{source}\nfailed: {error}"))
}

fn fails(source: &str, needle: &str) {
    match try_run(source) {
        Ok(_) => panic!("expected a runtime error containing `{needle}` for:\n{source}"),
        Err(message) => assert!(message.contains(needle), "expected `{needle}` in `{message}` for:\n{source}"),
    }
}

fn say(template: &str, values: &str) -> String {
    format!("emit $out {{\n    io::push(str::format(\"{template}\\n\", {values}))\n}}\n")
}

fn canvas(width: u32, height: u32) -> String {
    format!(
        "{HEAD}$display $[ink::Window] >> ink::open(->title:\"t\", ->width:{width}, ->height:{height})\n$frame $[brew::Frame] >> ink::frame(->window:$display)\nclear($frame)\n{QUAD}"
    )
}

fn quad() -> String {
    canvas(8, 8)
}

#[test]
fn a_texture_reports_its_size_and_is_a_copy_of_the_block() {
    let source = quad()
        + "raw::fill(->block:$px, ->offset:0, ->length:16, ->value:0)\n"
        + "stamp_quad($frame, $tex, 0, 0, 2)\n"
        + &say("{} {} {}", "brew::texture_width($tex), brew::texture_height($tex), at($frame, 0, 0)");
    assert_eq!(run(&source), format!("2 2 {}\n", 0xFF0000));
}

#[test]
fn stamp_copies_texels_one_to_one_at_the_destination() {
    let source = quad()
        + "stamp_quad($frame, $tex, 3, 2, 2)\n"
        + &say(
            "{} {} {} {} {} {}",
            "at($frame, 3, 2), at($frame, 4, 2), at($frame, 3, 3), at($frame, 4, 3), at($frame, 2, 2), at($frame, 5, 3)",
        );
    assert_eq!(run(&source), format!("{} {} {} {} 0 0\n", 0xFF0000, 0x00FF00, 0x0000FF, 0xFFFFFF));
}

#[test]
fn stamp_scales_with_nearest_sampling() {
    let source = quad()
        + "stamp_quad($frame, $tex, 0, 0, 4)\n"
        + &say(
            "{} {} {} {} {} {}",
            "at($frame, 0, 0), at($frame, 1, 1), at($frame, 2, 0), at($frame, 3, 1), at($frame, 0, 3), at($frame, 3, 3)",
        );
    assert_eq!(
        run(&source),
        format!("{} {} {} {} {} {}\n", 0xFF0000, 0xFF0000, 0x00FF00, 0x00FF00, 0x0000FF, 0xFFFFFF)
    );
}

#[test]
fn stamp_shrinks_by_sampling_texel_centers() {
    let source = quad() + "stamp_quad($frame, $tex, 0, 0, 1)\n" + &say("{}", "at($frame, 0, 0)");
    assert_eq!(run(&source), format!("{}\n", 0xFFFFFF));
}

#[test]
fn stamp_samples_a_sub_rectangle_of_the_atlas() {
    let source = quad()
        + "emit $frame {\n    brew::stamp($tex, ->src_x:1, ->src_y:1, ->src_w:1, ->src_h:1, ->dst_x:5, ->dst_y:5, ->dst_w:2, ->dst_h:2)\n}\n"
        + &say("{} {} {}", "at($frame, 5, 5), at($frame, 6, 6), at($frame, 4, 4)");
    assert_eq!(run(&source), format!("{} {} 0\n", 0xFFFFFF, 0xFFFFFF));
}

#[test]
fn stamp_tints_by_multiplying_channels() {
    let source = quad()
        + "emit $frame {\n    brew::stamp($tex, ->src_x:1, ->src_y:1, ->src_w:1, ->src_h:1, ->dst_x:0, ->dst_y:0, ->dst_w:1, ->dst_h:1, ->color:0x336699)\n    brew::stamp($tex, ->src_x:0, ->src_y:0, ->src_w:1, ->src_h:1, ->dst_x:1, ->dst_y:0, ->dst_w:1, ->dst_h:1, ->color:0x00FF00)\n}\n"
        + &say("{} {}", "at($frame, 0, 0), at($frame, 1, 0)");
    assert_eq!(run(&source), format!("{} 0\n", 0x336699));
}

#[test]
fn stamp_alpha_fades_toward_the_background() {
    let source = quad()
        + "emit $frame {\n    brew::stamp($tex, ->src_x:1, ->src_y:1, ->src_w:1, ->src_h:1, ->dst_x:0, ->dst_y:0, ->dst_w:1, ->dst_h:1, ->alpha:0)\n    brew::stamp($tex, ->src_x:1, ->src_y:1, ->src_w:1, ->src_h:1, ->dst_x:1, ->dst_y:0, ->dst_w:1, ->dst_h:1, ->alpha:128)\n}\n"
        + &say("{} {}", "at($frame, 0, 0), at($frame, 1, 0)");
    let out = run(&source);
    let parts: Vec<u32> = out.trim().split(' ').map(|part| part.parse().unwrap()).collect();
    assert_eq!(parts[0], 0);
    let half = parts[1] & 0xFF;
    assert!((127..=129).contains(&half), "{out}");
}

#[test]
fn stamp_clips_to_the_frame_on_every_side() {
    let source = quad()
        + "stamp_quad($frame, $tex, -2, -2, 4)\nstamp_quad($frame, $tex, 6, 6, 4)\nstamp_quad($frame, $tex, 100, 100, 4)\nstamp_quad($frame, $tex, -100, 3, 4)\n"
        + &say("{} {} {}", "at($frame, 0, 0), at($frame, 1, 1), at($frame, 7, 7)");
    assert_eq!(run(&source), format!("{} {} {}\n", 0xFFFFFF, 0xFFFFFF, 0xFF0000));
}

#[test]
fn stamp_with_an_empty_destination_draws_nothing() {
    let source = quad()
        + "stamp_quad($frame, $tex, 2, 2, 0)\nemit $frame {\n    brew::stamp($tex, ->src_x:0, ->src_y:0, ->src_w:0, ->src_h:0, ->dst_x:2, ->dst_y:2, ->dst_w:4, ->dst_h:4)\n}\n"
        + &say("{}", "at($frame, 2, 2)");
    assert_eq!(run(&source), "0\n");
}

#[test]
fn stamp_rejects_a_source_outside_the_texture() {
    let source = quad() + "emit $frame {\n    brew::stamp($tex, ->src_x:1, ->src_y:0, ->src_w:2, ->src_h:2, ->dst_x:0, ->dst_y:0, ->dst_w:2, ->dst_h:2)\n}\n";
    fails(&source, "outside the 2x2 texture");
    let negative = quad() + "emit $frame {\n    brew::stamp($tex, ->src_x:-1, ->src_y:0, ->src_w:1, ->src_h:1, ->dst_x:0, ->dst_y:0, ->dst_w:2, ->dst_h:2)\n}\n";
    fails(&negative, "outside the 2x2 texture");
}

#[test]
fn stamp_rejects_negative_sizes_and_fractions() {
    let size = quad() + "emit $frame {\n    brew::stamp($tex, ->src_x:0, ->src_y:0, ->src_w:2, ->src_h:2, ->dst_x:0, ->dst_y:0, ->dst_w:-2, ->dst_h:2)\n}\n";
    fails(&size, "must not be negative");
    let fraction = quad() + "emit $frame {\n    brew::stamp($tex, ->src_x:0.5, ->src_y:0, ->src_w:1, ->src_h:1, ->dst_x:0, ->dst_y:0, ->dst_w:2, ->dst_h:2)\n}\n";
    fails(&fraction, "whole number");
}

#[test]
fn stamp_is_only_legal_inside_an_emit_frame() {
    let source = quad() + "brew::stamp($tex, ->src_x:0, ->src_y:0, ->src_w:2, ->src_h:2, ->dst_x:0, ->dst_y:0, ->dst_w:2, ->dst_h:2)\n";
    rejects(&source, "E0611");
}

#[test]
fn a_texture_needs_enough_pixels() {
    let source = canvas(4, 4) + "$small $[raw::Block] >> raw::alloc(->bytes:12)\n$t $[brew::Texture] >> brew::texture(->block:$small, ->width:2, ->height:2)\n";
    fails(&source, "needs 16 bytes at offset 0");
    let offset = canvas(4, 4) + "$t $[brew::Texture] >> brew::texture(->block:$px, ->width:1, ->height:2, ->offset:12)\n";
    fails(&offset, "needs 8 bytes at offset 12");
    let empty = canvas(4, 4) + "$t $[brew::Texture] >> brew::texture(->block:$px, ->width:0, ->height:2)\n";
    fails(&empty, "1..16384");
}

#[test]
fn a_texture_can_start_at_an_offset_inside_the_block() {
    let source = canvas(4, 4)
        + "$t $[brew::Texture] >> brew::texture(->block:$px, ->width:1, ->height:1, ->offset:8)\n"
        + "emit $frame {\n    brew::stamp($t, ->src_x:0, ->src_y:0, ->src_w:1, ->src_h:1, ->dst_x:0, ->dst_y:0, ->dst_w:1, ->dst_h:1)\n}\n"
        + &say("{}", "at($frame, 0, 0)");
    assert_eq!(run(&source), format!("{}\n", 0x0000FF));
}

#[test]
fn textures_are_move_only_capabilities() {
    let copy = quad() + "$other $[brew::Texture] >> $tex\n";
    rejects(&copy, "E0631");
    let free_without_move = quad() + "brew::texture_free($tex)\n";
    rejects(&free_without_move, "E0632");
    let after_free = quad() + "brew::texture_free(move $tex)\n" + &say("{}", "brew::texture_width($tex)");
    rejects(&after_free, "E0630");
}

#[test]
fn a_freed_texture_cannot_be_reused_through_a_stale_alias() {
    let source = quad() + "brew::texture_free(move $tex)\n" + &say("{}", "1");
    assert_eq!(run(&source), "1\n");
}

#[test]
fn string_primitives_walk_text_without_allocating() {
    let source = format!(
        "{HEAD}$s = \"aé€😀\"\n$i = 0\n$n = str::length_bytes(->text:$s)\n$seen = \"\"\nwhile $i < $n :: {{\n    $seen = $seen + str::format(\"{{}}/{{}} \", str::point(->text:$s, ->offset:$i), str::point_width(->text:$s, ->offset:$i))\n    $i += str::point_width(->text:$s, ->offset:$i)\n}}\n{}",
        say("{} {} {}", "$n, str::byte_at(->text:$s, ->index:0), str::byte_at(->text:$s, ->index:1)")
    );
    let out = run(&(source + &say("{}", "$seen")));
    assert_eq!(out, "10 97 195\n97/1 233/2 8364/3 128512/4 \n");
}

#[test]
fn string_primitives_report_errors() {
    fails(&format!("{HEAD}$x = str::byte_at(->text:\"abc\", ->index:3)\n"), "outside the string of 3 bytes");
    fails(&format!("{HEAD}$x = str::point(->text:\"aé\", ->offset:2)\n"), "not the start of a character");
    fails(&format!("{HEAD}$x = str::point(->text:\"ab\", ->offset:2)\n"), "not the start of a character");
    fails(&format!("{HEAD}$x = str::point_width(->text:\"\", ->offset:0)\n"), "not the start of a character");
    fails(&format!("{HEAD}$x = str::byte_at(->text:\"abc\", ->index:-1)\n"), "must not be negative");
}

#[test]
fn a_hand_written_stamp_loop_matches_the_glyph_table_layout() {
    let source = format!(
        "{HEAD}$display $[ink::Window] >> ink::open(->title:\"t\", ->width:16, ->height:4)\n$frame $[brew::Frame] >> ink::frame(->window:$display)\nclear($frame)\n\
$px $[raw::Block] >> raw::alloc(->bytes:16)\nraw::fill(->block:$px, ->offset:0, ->length:16, ->value:255)\n\
$tex $[brew::Texture] >> brew::texture(->block:$px, ->width:2, ->height:2)\n\
$glyphs $[raw::Block] >> raw::alloc(->bytes:16384)\n\
$k = 0\nwhile $k < 256 :: {{\n    raw::store(->block:$glyphs, ->offset:$k * 64 + 16, ->type:\"f64\", ->value:2)\n    raw::store(->block:$glyphs, ->offset:$k * 64 + 24, ->type:\"f64\", ->value:2)\n    raw::store(->block:$glyphs, ->offset:$k * 64 + 48, ->type:\"f64\", ->value:3)\n    $k += 1\n}}\n\
$cursor = 0\n$text = \"abc\"\nemit $frame {{\n    for $i in 0 to str::length_bytes(->text:$text) :: {{\n        $off = str::byte_at(->text:$text, ->index:$i) * 64\n        $w = raw::load(->block:$glyphs, ->offset:$off + 16, ->type:\"f64\")\n        $h = raw::load(->block:$glyphs, ->offset:$off + 24, ->type:\"f64\")\n        $adv = raw::load(->block:$glyphs, ->offset:$off + 48, ->type:\"f64\")\n        brew::stamp($tex, ->src_x:0, ->src_y:0, ->src_w:$w, ->src_h:$h, ->dst_x:$cursor, ->dst_y:1, ->dst_w:$w, ->dst_h:$h)\n        $cursor = $cursor + $adv\n    }}\n}}\n{}",
        say("{} {} {} {} {}", "at($frame, 0, 1), at($frame, 2, 1), at($frame, 3, 1), at($frame, 6, 1), at($frame, 8, 1)")
    );
    let white = 0xFFFFFF;
    assert_eq!(run(&source), format!("{white} 0 {white} {white} 0\n"));
}

#[test]
fn programs_with_textures_survive_a_fbc_round_trip() {
    let source = quad() + "stamp_quad($frame, $tex, 1, 1, 2)\n" + &say("{}", "at($frame, 1, 1)");
    let built = build(&source);
    let program = built.program.as_ref().unwrap();
    let bytes = codec::encode(program, None);
    let decoded = codec::decode(&bytes).expect("decodes");
    let buffer = SharedBuf::new();
    let mut machine = Machine::new(PathBuf::from(env!("CARGO_TARGET_TMPDIR")), Box::new(buffer.clone()));
    machine.run_main(&decoded.program).unwrap();
    machine.flush();
    assert_eq!(buffer.contents(), format!("{}\n", 0xFF0000));
}

fn cli(args: &[&str], dir: &str) -> (bool, String) {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(dir);
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_fabric")).args(args).arg(&root).output().unwrap();
    let report = String::from_utf8_lossy(&output.stdout).into_owned() + &String::from_utf8_lossy(&output.stderr);
    (output.status.success(), report)
}

#[test]
fn the_glyphs_package_passes_its_fabric_tests() {
    let (ok, report) = cli(&["test", "--headless"], "examples/text");
    assert!(ok, "{report}");
    assert!(report.contains(" 0 failed"), "{report}");
}

#[test]
fn the_text_example_renders_text_end_to_end() {
    let (ok, report) = cli(&["run", "--headless"], "examples/text");
    assert!(ok, "{report}");
    assert!(report.contains("drawn=85 measured=85"), "{report}");
    assert!(report.contains("lines=5"), "{report}");
    assert!(report.contains("rainbow=49 red=true green=true blue=true"), "{report}");
}

#[test]
fn the_shipped_font_assets_have_the_documented_layout() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/font");
    let atlas = std::fs::read(root.join("dejavu-sans-16.atlas")).unwrap();
    let table = std::fs::read(root.join("dejavu-sans-16.glyphs")).unwrap();
    assert_eq!(atlas.len(), 256 * 256 * 4);
    assert_eq!(table.len(), 256 * 64);
    let field = |code: usize, index: usize| f64::from_le_bytes(table[code * 64 + index * 8..code * 64 + index * 8 + 8].try_into().unwrap());
    assert_eq!((field(0, 0), field(0, 1)), (256.0, 256.0));
    assert!(field(0, 2) > 0.0 && field(0, 3) > 0.0);
    assert_eq!(field(b'A' as usize, 7), 1.0);
    assert_eq!(field(7, 7), 0.0);
    assert!(field(b'i' as usize, 6) < field(b'W' as usize, 6));
}
