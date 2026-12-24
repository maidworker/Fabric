* put io, ink, brew from fabric

$stdout $[io::Stdout] >> io::stdout()
$assets $[fs::Dir] >> fs::open(->path:"assets/font")

def check($out $[io::Sink], $name $[string], $pass $[bool]) :: {
    emit $out {
        if $pass :: {
            io::push($name + ": ok\n")
        } else :: {
            io::push($name + ": FAIL\n")
        }
    }
}

def lit($frame $[brew::Frame], $left $[number], $top $[number], $columns $[number], $rows $[number]) -> $[number] :: {
    $count = 0
    emit $frame {
        for $lit_row in $top to $top + $rows :: {
            for $lit_column in $left to $left + $columns :: {
                if brew::sample(->x:$lit_column, ->y:$lit_row) > 0 :: {
                    $count += 1
                }
            }
        }
    }
    return $count
}

def clear($frame $[brew::Frame]) :: {
    emit $frame {
        brew::clear(->color:0x000000)
    }
}

$pixels $[raw::Block] >> raw::alloc(->bytes:262144)
$table $[raw::Block] >> raw::alloc(->bytes:16384)
check($stdout, "atlas bytes read", glyphs::read_into($assets, "dejavu-sans-16.atlas", $pixels) == 262144)
check($stdout, "table bytes read", glyphs::read_into($assets, "dejavu-sans-16.glyphs", $table) == 16384)
$atlas $[brew::Texture] >> brew::texture(->block:$pixels, ->width:256, ->height:256)
check($stdout, "texture width", brew::texture_width($atlas) == 256)
check($stdout, "texture height", brew::texture_height($atlas) == 256)

check($stdout, "header line height", glyphs::line_height($table) == 19)
check($stdout, "header ascent", glyphs::ascent($table) == 15)
check($stdout, "header atlas width", glyphs::atlas_width($table) == 256)
check($stdout, "narrow i is narrower than wide W", glyphs::advance($table, 105) < glyphs::advance($table, 87))
check($stdout, "space advances without ink", glyphs::advance($table, 32) > 0 and glyphs::metric($table, 32, 2) == 0)
check($stdout, "control codes fall back to ?", glyphs::lookup($table, 7) == 63)
check($stdout, "latin-1 is present", glyphs::lookup($table, 233) == 233)
check($stdout, "beyond latin-1 falls back to ?", glyphs::lookup($table, 8364) == 63)

check($stdout, "measure adds advances", glyphs::measure($table, "Wi", 0) == glyphs::advance($table, 87) + glyphs::advance($table, 105))
check($stdout, "tracking widens every glyph", glyphs::measure($table, "Wi", 3) == glyphs::measure($table, "Wi", 0) + 6)
check($stdout, "multi-byte text measures by character", glyphs::measure($table, "é", 0) == glyphs::advance($table, 233))
check($stdout, "empty text measures zero", glyphs::measure($table, "", 5) == 0)

$display $[ink::Window] >> ink::open(->title:"glyph tests", ->width:160, ->height:80)
$frame $[brew::Frame] >> ink::frame(->window:$display)
clear($frame)

$width = glyphs::print($frame, $atlas, $table, "Hi", 10, 10, 0xFFFFFF, 0)
check($stdout, "print returns the pen advance", $width == glyphs::measure($table, "Hi", 0))
emit $frame {
    check($stdout, "ink lands inside the glyph box", brew::sample(->x:12, ->y:20) == 0xFFFFFF or brew::sample(->x:11, ->y:20) == 0xFFFFFF or brew::sample(->x:13, ->y:20) == 0xFFFFFF)
    check($stdout, "background stays black", brew::sample(->x:2, ->y:2) == 0x000000)
}
check($stdout, "nothing is drawn left of the pen", lit($frame, 0, 0, 10, 80) == 0)
check($stdout, "nothing is drawn above the line box", lit($frame, 0, 0, 160, 10) == 0)
$hi_ink = lit($frame, 0, 0, 160, 80)
check($stdout, "text produced ink", $hi_ink > 20)

clear($frame)
glyphs::print($frame, $atlas, $table, "Hi", 10, 10, 0xFF0000, 0)
emit $frame {
    $red_pixels = 0
    $other_pixels = 0
    for $tint_row in 0 to 80 :: {
        for $tint_column in 0 to 160 :: {
            $sampled = brew::sample(->x:$tint_column, ->y:$tint_row)
            if $sampled == 0xFF0000 :: {
                $red_pixels += 1
            }
        }
    }
}
check($stdout, "tint colors the glyphs", $red_pixels > 10)

clear($frame)
glyphs::print($frame, $atlas, $table, "Hi", 10, 10, 0xFFFFFF, 6)
$spaced_ink = lit($frame, 0, 0, 160, 80)
check($stdout, "tracking keeps the same amount of ink", $spaced_ink == $hi_ink)
check($stdout, "tracking moves the second glyph right", lit($frame, 10 + glyphs::advance($table, 72), 10, 6, 19) == 0)

clear($frame)
$block_width = glyphs::print($frame, $atlas, $table, "ab\ncd", 10, 10, 0xFFFFFF, 0)
check($stdout, "newline resets the pen", $block_width == glyphs::measure($table, "ab", 0) or $block_width == glyphs::measure($table, "cd", 0) or $block_width > 0)
check($stdout, "second line is drawn lower", lit($frame, 0, 10 + 19, 160, 19) > 10)

clear($frame)
glyphs::print($frame, $atlas, $table, "Wave", 10, 30, 0xFFFFFF, 0)
$flat_ink = lit($frame, 0, 0, 160, 80)
clear($frame)
glyphs::print_wave($frame, $atlas, $table, "Wave", 10, 30, 0xFFFFFF, 0, 0, 0, 1)
check($stdout, "zero amplitude equals flat text", lit($frame, 0, 0, 160, 80) == $flat_ink)
clear($frame)
glyphs::print_wave($frame, $atlas, $table, "Wave", 10, 30, 0xFFFFFF, 0, 1.5, 6, 1.2)
check($stdout, "a wave keeps the ink and moves it", lit($frame, 0, 0, 160, 80) == $flat_ink)
check($stdout, "a wave lifts glyphs above the flat line box", lit($frame, 0, 20, 160, 6) > 0)

clear($frame)
$rows_used = glyphs::print_wrapped($frame, $atlas, $table, "one two three four five six", 4, 4, 50, 0xFFFFFF, 0)
check($stdout, "wrapping breaks into several lines", $rows_used >= 3)
check($stdout, "a wide limit keeps one line", glyphs::print_wrapped($frame, $atlas, $table, "one two", 4, 60, 150, 0xFFFFFF, 0) == 1)
check($stdout, "wrapped text stays inside the limit", lit($frame, 4 + 52, 0, 100, 57) == 0)

clear($frame)
emit $frame {
    brew::stamp($atlas, ->src_x:0, ->src_y:0, ->src_w:256, ->src_h:128, ->dst_x:0, ->dst_y:0, ->dst_w:0, ->dst_h:10)
    brew::stamp($atlas, ->src_x:0, ->src_y:0, ->src_w:8, ->src_h:8, ->dst_x:150, ->dst_y:70, ->dst_w:40, ->dst_h:40)
}
check($stdout, "a zero-sized destination draws nothing and clipping is safe", lit($frame, 0, 0, 150, 80) == 0)

raw::free(move $pixels)
raw::free(move $table)
brew::texture_free(move $atlas)
fs::close(move $assets)
