* put io, ink, brew from fabric

$stdout $[io::Stdout] >> io::stdout()
$assets $[fs::Dir] >> fs::open(->path:"assets/font")

def say($out $[io::Sink], $text $[string]) :: {
    emit $out {
        io::push($text)
    }
}

def dump($out $[io::Sink], $frame $[brew::Frame], $left $[number], $top $[number], $columns $[number], $rows $[number]) :: {
    emit $frame {
        for $dump_row in $top to $top + $rows :: {
            $dump_line = ""
            for $dump_column in $left to $left + $columns :: {
                if brew::sample(->x:$dump_column, ->y:$dump_row) > 0x606060 :: {
                    $dump_line = $dump_line + "#"
                } else :: {
                    $dump_line = $dump_line + "."
                }
            }
            say($out, $dump_line + "\n")
        }
    }
}

def rainbow($frame $[brew::Frame], $texture $[brew::Texture], $table $[raw::Block], $text $[string], $x $[number], $y $[number]) -> $[number] :: {
    $rb_pen = $x
    $rb_at = 0
    $rb_size = str::length_bytes(->text:$text)
    while $rb_at < $rb_size :: {
        $rb_point = glyphs::lookup($table, str::point(->text:$text, ->offset:$rb_at))
        $rb_row = $rb_point * 64
        $rb_hue = $rb_at % 3
        $rb_color = 0x40FF40
        if $rb_hue == 0 :: {
            $rb_color = 0xFF4040
        }
        if $rb_hue == 2 :: {
            $rb_color = 0x4040FF
        }
        emit $frame {
            brew::stamp(
                $texture,
                ->src_x:raw::load(->block:$table, ->offset:$rb_row, ->type:"f64"),
                ->src_y:raw::load(->block:$table, ->offset:$rb_row + 8, ->type:"f64"),
                ->src_w:raw::load(->block:$table, ->offset:$rb_row + 16, ->type:"f64"),
                ->src_h:raw::load(->block:$table, ->offset:$rb_row + 24, ->type:"f64"),
                ->dst_x:$rb_pen + raw::load(->block:$table, ->offset:$rb_row + 32, ->type:"f64"),
                ->dst_y:$y + raw::load(->block:$table, ->offset:$rb_row + 40, ->type:"f64"),
                ->dst_w:raw::load(->block:$table, ->offset:$rb_row + 16, ->type:"f64"),
                ->dst_h:raw::load(->block:$table, ->offset:$rb_row + 24, ->type:"f64"),
                ->color:$rb_color
            )
        }
        $rb_pen = $rb_pen + glyphs::advance($table, $rb_point)
        $rb_at += str::point_width(->text:$text, ->offset:$rb_at)
    }
    return $rb_pen - $x
}

def count($frame $[brew::Frame], $color $[number], $columns $[number], $rows $[number]) -> $[number] :: {
    $count_total = 0
    emit $frame {
        for $count_row in 0 to $rows :: {
            for $count_column in 0 to $columns :: {
                if brew::sample(->x:$count_column, ->y:$count_row) == $color :: {
                    $count_total += 1
                }
            }
        }
    }
    return $count_total
}

$pixels $[raw::Block] >> raw::alloc(->bytes:262144)
$table $[raw::Block] >> raw::alloc(->bytes:16384)
glyphs::read_into($assets, "dejavu-sans-16.atlas", $pixels)
glyphs::read_into($assets, "dejavu-sans-16.glyphs", $table)
$atlas $[brew::Texture] >> brew::texture(->block:$pixels, ->width:256, ->height:256)

$display $[ink::Window] >> ink::open(->title:"text", ->width:200, ->height:64)
$frame $[brew::Frame] >> ink::frame(->window:$display)

emit $frame {
    brew::clear(->color:0x000000)
}

$drawn = glyphs::print($frame, $atlas, $table, "Fabric text", 2, 2, 0xFFFFFF, 0)
$measured = glyphs::measure($table, "Fabric text", 0)
say($stdout, str::format("drawn={} measured={}\n", $drawn, $measured))
dump($stdout, $frame, 0, 0, 80, 22)

emit $frame {
    brew::clear(->color:0x000000)
}
$lines = glyphs::print_wrapped($frame, $atlas, $table, "the quick brown fox jumps", 2, 2, 70, 0xFFFFFF, 0)
say($stdout, str::format("lines={}\n", $lines))
dump($stdout, $frame, 0, 0, 72, 60)


emit $frame {
    brew::clear(->color:0x000000)
}
$rainbow_width = rainbow($frame, $atlas, $table, "Fabric", 2, 2)
say($stdout, str::format("rainbow={} red={} green={} blue={}\n", $rainbow_width, count($frame, 0xFF4040, 200, 64) > 0, count($frame, 0x40FF40, 200, 64) > 0, count($frame, 0x4040FF, 200, 64) > 0))

raw::free(move $pixels)
raw::free(move $table)
brew::texture_free(move $atlas)
fs::close(move $assets)
