^ Shared FOS desktop helpers: memory access, rectangles, colours, C strings and the C services that remain.

$g_boxes = 0
$g_box_next = 0
$g_out = 0
$g_out_cap = 0
$g_out_len = 0

@extern("kmalloc")
@abi("u64->ptr")
def heap::alloc($size $[number]) -> $[number] :: {
    return 0
}

@extern("kfree")
@abi("ptr->")
def heap::free($address $[number]) :: {
}

@extern("heap_init")
@abi("ptr,u64->")
def heap::init($base $[number], $size $[number]) :: {
}

@extern("heap_used")
@abi("->u64")
def heap::used() -> $[number] :: {
    return 0
}

@extern("heap_size")
@abi("->u64")
def heap::size() -> $[number] :: {
    return 0
}

@extern("font_load")
@abi("ptr,u64->ptr")
def ttf::load($data $[number], $size $[number]) -> $[number] :: {
    return 0
}

@extern("font_line")
@abi("ptr,i32->i32")
def ttf::line($font $[number], $size $[number]) -> $[number] :: {
    return 0
}

@extern("font_width")
@abi("ptr,i32,ptr->i32")
def ttf::width($font $[number], $size $[number], $value $[number]) -> $[number] :: {
    return 0
}

@extern("font_fit")
@abi("ptr,i32,ptr,i32,ptr,i32->i32")
def ttf::fit($font $[number], $size $[number], $value $[number], $limit $[number], $out $[number], $capacity $[number]) -> $[number] :: {
    return 0
}

@extern("font_glyph_cache_size")
@abi("->i32")
def ttf::cached() -> $[number] :: {
    return 0
}

@extern("gfx_text")
@abi("ptr,i32,i32,i32,ptr,u32->i32")
def gfx::text($font $[number], $size $[number], $x $[number], $y $[number], $value $[number], $color $[number]) -> $[number] :: {
    return 0
}

@unsafe
def mem::u8($at $[number]) -> $[number] :: {
    $m $[raw::Block] >> raw::map(->address:$at, ->length:1)
    return raw::load(->block:$m, ->offset:0, ->type:"u8")
}

@unsafe
def mem::i32($at $[number]) -> $[number] :: {
    $m $[raw::Block] >> raw::map(->address:$at, ->length:4)
    return raw::load(->block:$m, ->offset:0, ->type:"i32")
}

@unsafe
def mem::u32($at $[number]) -> $[number] :: {
    $m $[raw::Block] >> raw::map(->address:$at, ->length:4)
    return raw::load(->block:$m, ->offset:0, ->type:"u32")
}

@unsafe
def mem::u64($at $[number]) -> $[number] :: {
    $m $[raw::Block] >> raw::map(->address:$at, ->length:8)
    return raw::load(->block:$m, ->offset:0, ->type:"u64")
}

@unsafe
def mem::put8($at $[number], $value $[number]) :: {
    $m $[raw::Block] >> raw::map(->address:$at, ->length:1)
    raw::store(->block:$m, ->offset:0, ->type:"u8", ->value:$value)
}

@unsafe
def mem::put32($at $[number], $value $[number]) :: {
    $m $[raw::Block] >> raw::map(->address:$at, ->length:4)
    raw::store(->block:$m, ->offset:0, ->type:"u32", ->value:$value)
}

@unsafe
def mem::puti($at $[number], $value $[number]) :: {
    $m $[raw::Block] >> raw::map(->address:$at, ->length:4)
    raw::store(->block:$m, ->offset:0, ->type:"i32", ->value:$value)
}

@unsafe
def mem::put64($at $[number], $value $[number]) :: {
    $m $[raw::Block] >> raw::map(->address:$at, ->length:8)
    raw::store(->block:$m, ->offset:0, ->type:"u64", ->value:$value)
}

@unsafe
def mem::copy($to $[number], $from $[number], $length $[number]) :: {
    if $length > 0 :: {
        $source $[raw::Block] >> raw::map(->address:$from, ->length:$length)
        $target $[raw::Block] >> raw::map(->address:$to, ->length:$length)
        raw::copy(->from:$source, ->from_offset:0, ->to:$target, ->to_offset:0, ->length:$length)
    }
}

@unsafe
def mem::fill($to $[number], $value $[number], $length $[number]) :: {
    if $length > 0 :: {
        $target $[raw::Block] >> raw::map(->address:$to, ->length:$length)
        raw::fill(->block:$target, ->offset:0, ->length:$length, ->value:$value)
    }
}

def mem::new($length $[number]) -> $[number] :: {
    $address = heap::alloc($length)
    if $address !~ 0 :: {
        mem::fill($address, 0, $length)
    }
    return $address
}

def cs::z($value $[raw::Block]) -> $[number] :: {
    return raw::address(->block:$value)
}

def cs::len($value $[number]) -> $[number] :: {
    $length = 0
    while mem::u8($value + $length) !~ 0 :: {
        $length += 1
    }
    return $length
}

def cs::eq($a $[number], $b $[number]) -> $[bool] :: {
    $index = 0
    while true :: {
        $left = mem::u8($a + $index)
        if $left !~ mem::u8($b + $index) :: {
            return false
        }
        if $left ~ 0 :: {
            return true
        }
        $index += 1
    }
    return false
}

def cs::starts($value $[number], $prefix $[number]) -> $[bool] :: {
    $index = 0
    while mem::u8($prefix + $index) !~ 0 :: {
        if mem::u8($value + $index) !~ mem::u8($prefix + $index) :: {
            return false
        }
        $index += 1
    }
    return true
}

def cs::ends($value $[number], $suffix $[number]) -> $[bool] :: {
    $a = cs::len($value)
    $b = cs::len($suffix)
    if $a < $b :: {
        return false
    }
    return cs::eq($value + $a - $b, $suffix)
}

def cs::lower($c $[number]) -> $[number] :: {
    if $c >= 65 and $c <= 90 :: {
        return $c + 32
    }
    return $c
}

def cs::contains($hay $[number], $needle $[number]) -> $[bool] :: {
    if mem::u8($needle) ~ 0 :: {
        return true
    }
    while mem::u8($hay) !~ 0 :: {
        $i = 0
        while mem::u8($hay + $i) !~ 0 and mem::u8($needle + $i) !~ 0 and cs::lower(mem::u8($hay + $i)) ~ cs::lower(mem::u8($needle + $i)) :: {
            $i += 1
        }
        if mem::u8($needle + $i) ~ 0 :: {
            return true
        }
        $hay += 1
    }
    return false
}

def txt::begin($buffer $[number], $capacity $[number]) :: {
    $g_out = $buffer
    $g_out_cap = $capacity
    $g_out_len = 0
    mem::put8($buffer, 0)
}

def txt::char($c $[number]) :: {
    if $g_out_len + 1 < $g_out_cap :: {
        mem::put8($g_out + $g_out_len, $c)
        $g_out_len += 1
        mem::put8($g_out + $g_out_len, 0)
    }
}

def txt::str($value $[number]) :: {
    $index = 0
    while mem::u8($value + $index) !~ 0 :: {
        txt::char(mem::u8($value + $index))
        $index += 1
    }
}

@unsafe
def txt::add($value $[raw::Block]) :: {
    $index = 0
    while $index < raw::size(->block:$value) :: {
        txt::char(raw::load(->block:$value, ->offset:$index, ->type:"u8"))
        $index += 1
    }
}

def txt::pad($value $[number], $width $[number], $fill $[number]) :: {
    $n = $value
    if $n < 0 :: {
        txt::char(45)
        $n = -$n
        $width -= 1
    }
    $divisor = 1
    $digits = 1
    while calc::floor(->value:$n / $divisor) >= 10 :: {
        $divisor *= 10
        $digits += 1
    }
    while $digits < $width :: {
        txt::char($fill)
        $digits += 1
    }
    while $divisor >= 1 :: {
        $digit = calc::floor(->value:$n / $divisor)
        txt::char(48 + $digit)
        $n -= $digit * $divisor
        $divisor = calc::floor(->value:$divisor / 10)
    }
}

def txt::int($value $[number]) :: {
    txt::pad($value, 0, 32)
}

@unsafe
def txt::kib($kib $[number]) :: {
    $scratch = box::new(0, 0, 0, 0)
    $view $[raw::Block] >> raw::map(->address:$scratch, ->length:16)
    fos::fmt_kib($view, 16, $kib)
    txt::str($scratch)
}

@unsafe
def txt::bytes($count $[number]) :: {
    $scratch = box::new(0, 0, 0, 0)
    $view $[raw::Block] >> raw::map(->address:$scratch, ->length:16)
    fos::fmt_size($view, 16, $count)
    txt::str($scratch)
}

def box::new($x $[number], $y $[number], $w $[number], $h $[number]) -> $[number] :: {
    $r = $g_boxes + $g_box_next * 16
    $g_box_next += 1
    if $g_box_next >= 8192 :: {
        $g_box_next = 0
    }
    box::set($r, $x, $y, $w, $h)
    return $r
}

@unsafe
def box::set($r $[number], $x $[number], $y $[number], $w $[number], $h $[number]) :: {
    $m $[raw::Block] >> raw::map(->address:$r, ->length:16)
    raw::store(->block:$m, ->offset:0, ->type:"i32", ->value:$x)
    raw::store(->block:$m, ->offset:4, ->type:"i32", ->value:$y)
    raw::store(->block:$m, ->offset:8, ->type:"i32", ->value:$w)
    raw::store(->block:$m, ->offset:12, ->type:"i32", ->value:$h)
}

def box::x($r $[number]) -> $[number] :: {
    return mem::i32($r)
}

def box::y($r $[number]) -> $[number] :: {
    return mem::i32($r + 4)
}

def box::w($r $[number]) -> $[number] :: {
    return mem::i32($r + 8)
}

def box::h($r $[number]) -> $[number] :: {
    return mem::i32($r + 12)
}

def box::copy($to $[number], $from $[number]) :: {
    mem::copy($to, $from, 16)
}

def box::empty($r $[number]) -> $[bool] :: {
    return box::w($r) <= 0 or box::h($r) <= 0
}

def box::hit($r $[number], $x $[number], $y $[number]) -> $[bool] :: {
    return $x >= box::x($r) and $y >= box::y($r) and $x < box::x($r) + box::w($r) and $y < box::y($r) + box::h($r)
}

def box::intersect($a $[number], $b $[number]) -> $[number] :: {
    $x0 = calc::max(->a:box::x($a), ->b:box::x($b))
    $y0 = calc::max(->a:box::y($a), ->b:box::y($b))
    $x1 = calc::min(->a:box::x($a) + box::w($a), ->b:box::x($b) + box::w($b))
    $y1 = calc::min(->a:box::y($a) + box::h($a), ->b:box::y($b) + box::h($b))
    if $x1 <= $x0 or $y1 <= $y0 :: {
        return box::new(0, 0, 0, 0)
    }
    return box::new($x0, $y0, $x1 - $x0, $y1 - $y0)
}

def box::union($a $[number], $b $[number]) -> $[number] :: {
    if box::empty($a) :: {
        return $b
    }
    if box::empty($b) :: {
        return $a
    }
    $x0 = calc::min(->a:box::x($a), ->b:box::x($b))
    $y0 = calc::min(->a:box::y($a), ->b:box::y($b))
    $x1 = calc::max(->a:box::x($a) + box::w($a), ->b:box::x($b) + box::w($b))
    $y1 = calc::max(->a:box::y($a) + box::h($a), ->b:box::y($b) + box::h($b))
    return box::new($x0, $y0, $x1 - $x0, $y1 - $y0)
}

def box::inflate($r $[number], $d $[number]) -> $[number] :: {
    return box::new(box::x($r) - $d, box::y($r) - $d, box::w($r) + 2 * $d, box::h($r) + 2 * $d)
}

def col::argb($a $[number], $r $[number], $g $[number], $b $[number]) -> $[number] :: {
    return $a * 16777216 + $r * 65536 + $g * 256 + $b
}

def col::rgb($r $[number], $g $[number], $b $[number]) -> $[number] :: {
    return 4278190080 + $r * 65536 + $g * 256 + $b
}

def col::alpha($c $[number]) -> $[number] :: {
    return calc::floor(->value:$c / 16777216)
}

def col::with_alpha($c $[number], $a $[number]) -> $[number] :: {
    return $c - col::alpha($c) * 16777216 + $a * 16777216
}

def col::channel($c $[number], $shift $[number]) -> $[number] :: {
    return raw::bit_and(->a:raw::shift_right(->value:$c, ->bits:$shift), ->b:255)
}

def col::mix($a $[number], $b $[number], $t $[number]) -> $[number] :: {
    $result = 0
    $scale = 1
    for $i in 0 to 4 :: {
        $s = col::channel($a, $i * 8)
        $e = col::channel($b, $i * 8)
        $result += ($s + calc::trunc(->value:($e - $s) * $t / 255)) * $scale
        $scale *= 256
    }
    return $result
}
