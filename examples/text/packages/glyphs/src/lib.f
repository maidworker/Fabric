def glyphs::read_into($dir $[fs::Dir], $path $[string], $block $[raw::Block]) -> $[number] :: {
    $gl_stream $[fs::Stream] >> fs::open_stream($dir, $path)
    $gl_length = fs::size($dir, $path)
    $gl_read = stream::read_block(->stream:$gl_stream, ->block:$block, ->offset:0, ->length:$gl_length)
    stream::close(move $gl_stream)
    return $gl_read
}

def glyphs::metric($table $[raw::Block], $code $[number], $field $[number]) -> $[number] :: {
    return raw::load(->block:$table, ->offset:($code * 64) + ($field * 8), ->type:"f64")
}

def glyphs::atlas_width($table $[raw::Block]) -> $[number] :: {
    return glyphs::metric($table, 0, 0)
}

def glyphs::atlas_height($table $[raw::Block]) -> $[number] :: {
    return glyphs::metric($table, 0, 1)
}

def glyphs::line_height($table $[raw::Block]) -> $[number] :: {
    return glyphs::metric($table, 0, 2)
}

def glyphs::ascent($table $[raw::Block]) -> $[number] :: {
    return glyphs::metric($table, 0, 3)
}

def glyphs::advance($table $[raw::Block], $code $[number]) -> $[number] :: {
    return calc::round(->value:glyphs::metric($table, $code, 6))
}

def glyphs::lookup($table $[raw::Block], $point $[number]) -> $[number] :: {
    if $point < 0 or $point > 255 :: {
        return 63
    }
    if glyphs::metric($table, $point, 7) == 0 :: {
        return 63
    }
    return $point
}

def glyphs::measure($table $[raw::Block], $text $[string], $tracking $[number]) -> $[number] :: {
    $gl_width = 0
    $gl_offset = 0
    $gl_length = str::length_bytes(->text:$text)
    while $gl_offset < $gl_length :: {
        $gl_point = glyphs::lookup($table, str::point(->text:$text, ->offset:$gl_offset))
        $gl_offset += str::point_width(->text:$text, ->offset:$gl_offset)
        $gl_width += glyphs::advance($table, $gl_point) + $tracking
    }
    return $gl_width
}

def glyphs::print($frame $[brew::Frame], $texture $[brew::Texture], $table $[raw::Block], $text $[string], $x $[number], $y $[number], $color $[number], $tracking $[number]) -> $[number] :: {
    $gl_cursor = $x
    $gl_row = $y
    $gl_widest = 0
    $gl_length = str::length_bytes(->text:$text)
    emit $frame {
        $gl_offset = 0
        while $gl_offset < $gl_length :: {
            $gl_raw = str::point(->text:$text, ->offset:$gl_offset)
            $gl_offset += str::point_width(->text:$text, ->offset:$gl_offset)
            if $gl_raw == 10 :: {
                $gl_widest = calc::max(->a:$gl_widest, ->b:$gl_cursor - $x)
                $gl_cursor = $x
                $gl_row += glyphs::line_height($table)
            } else :: {
                $gl_point = glyphs::lookup($table, $gl_raw)
                brew::stamp(
                    $texture,
                    ->src_x:glyphs::metric($table, $gl_point, 0),
                    ->src_y:glyphs::metric($table, $gl_point, 1),
                    ->src_w:glyphs::metric($table, $gl_point, 2),
                    ->src_h:glyphs::metric($table, $gl_point, 3),
                    ->dst_x:$gl_cursor + glyphs::metric($table, $gl_point, 4),
                    ->dst_y:$gl_row + glyphs::metric($table, $gl_point, 5),
                    ->dst_w:glyphs::metric($table, $gl_point, 2),
                    ->dst_h:glyphs::metric($table, $gl_point, 3),
                    ->color:$color
                )
                $gl_cursor += glyphs::advance($table, $gl_point) + $tracking
            }
        }
    }
    return calc::max(->a:$gl_widest, ->b:$gl_cursor - $x)
}

def glyphs::print_wave($frame $[brew::Frame], $texture $[brew::Texture], $table $[raw::Block], $text $[string], $x $[number], $y $[number], $color $[number], $tracking $[number], $time $[number], $amplitude $[number], $wavelength $[number]) -> $[number] :: {
    $gl_cursor = $x
    $gl_index = 0
    $gl_length = str::length_bytes(->text:$text)
    emit $frame {
        $gl_offset = 0
        while $gl_offset < $gl_length :: {
            $gl_point = glyphs::lookup($table, str::point(->text:$text, ->offset:$gl_offset))
            $gl_offset += str::point_width(->text:$text, ->offset:$gl_offset)
            $gl_lift = calc::round(->value:$amplitude * calc::sin(->value:$time + ($gl_index * $wavelength)))
            brew::stamp(
                $texture,
                ->src_x:glyphs::metric($table, $gl_point, 0),
                ->src_y:glyphs::metric($table, $gl_point, 1),
                ->src_w:glyphs::metric($table, $gl_point, 2),
                ->src_h:glyphs::metric($table, $gl_point, 3),
                ->dst_x:$gl_cursor + glyphs::metric($table, $gl_point, 4),
                ->dst_y:$y + $gl_lift + glyphs::metric($table, $gl_point, 5),
                ->dst_w:glyphs::metric($table, $gl_point, 2),
                ->dst_h:glyphs::metric($table, $gl_point, 3),
                ->color:$color
            )
            $gl_cursor += glyphs::advance($table, $gl_point) + $tracking
            $gl_index++
        }
    }
    return $gl_cursor - $x
}

def glyphs::print_wrapped($frame $[brew::Frame], $texture $[brew::Texture], $table $[raw::Block], $text $[string], $x $[number], $y $[number], $max_width $[number], $color $[number], $tracking $[number]) -> $[number] :: {
    $gl_words $[list::List] >> str::split(->text:$text, ->separator:" ")
    $gl_count = list::length(->list:$gl_words)
    $gl_space = glyphs::advance($table, 32) + $tracking
    $gl_cursor = 0
    $gl_line = 0
    for $gl_i in 0 to $gl_count :: {
        $gl_word = list::get(->list:$gl_words, ->index:$gl_i)
        $gl_width = glyphs::measure($table, $gl_word, $tracking)
        if $gl_cursor > 0 and $gl_cursor + $gl_space + $gl_width > $max_width :: {
            $gl_line += 1
            $gl_cursor = 0
        }
        if $gl_cursor > 0 :: {
            $gl_cursor += $gl_space
        }
        glyphs::print($frame, $texture, $table, $gl_word, $x + $gl_cursor, $y + ($gl_line * glyphs::line_height($table)), $color, $tracking)
        $gl_cursor += $gl_width
    }
    list::free(move $gl_words)
    return $gl_line + 1
}
