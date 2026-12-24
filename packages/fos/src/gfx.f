^ Software renderer for the FOS desktop. Text stays in gfx/font.c, which reads the surface through gfx_surface.

$gfx_px = 0
$gfx_w = 0
$gfx_h = 0
$gfx_cx = 0
$gfx_cy = 0
$gfx_cw = 0
$gfx_ch = 0
$gfx_cursor = 0
$gfx_mask = 0

$sh_cx = 0
$sh_cy = 0
$sh_hw = 0
$sh_hh = 0
$sh_rtl = 0
$sh_rtr = 0
$sh_rbr = 0
$sh_rbl = 0
$sh_bw = 0
$sh_fill = 0
$sh_border = 0

@extern("fos_fallback_glyph")
@abi("i32->ptr")
def gfx::glyph($c $[number]) -> $[number] :: {
    return 0
}

def gfx::init($w $[number], $h $[number]) :: {
    $gfx_w = $w
    $gfx_h = $h
    $gfx_px = mem::new($w * $h * 4)
    $gfx_cursor = heap::alloc(16384)
    $gfx_mask = heap::alloc(2048)
    $gfx_cx = 0
    $gfx_cy = 0
    $gfx_cw = $w
    $gfx_ch = $h
}

def gfx::screen() -> $[number] :: {
    return box::new(0, 0, $gfx_w, $gfx_h)
}

def gfx::set_clip($r $[number]) :: {
    $c = box::intersect($r, gfx::screen())
    $gfx_cx = box::x($c)
    $gfx_cy = box::y($c)
    $gfx_cw = box::w($c)
    $gfx_ch = box::h($c)
}

def gfx::clip() -> $[number] :: {
    return box::new($gfx_cx, $gfx_cy, $gfx_cw, $gfx_ch)
}

def gfx::clipped($x $[number], $y $[number], $w $[number], $h $[number]) -> $[number] :: {
    return box::intersect(box::new($x, $y, $w, $h), gfx::clip())
}

@export("gfx_surface")
@abi("ptr->")
def gfx::surface($out $[number]) :: {
    mem::put64($out, $gfx_px)
    mem::puti($out + 8, $gfx_w)
    mem::puti($out + 12, $gfx_cx)
    mem::puti($out + 16, $gfx_cy)
    mem::puti($out + 20, $gfx_cw)
    mem::puti($out + 24, $gfx_ch)
}

def gfx::at($x $[number], $y $[number]) -> $[number] :: {
    return $gfx_px + ($y * $gfx_w + $x) * 4
}

@unsafe
def gfx::blend($at $[number], $c $[number], $a $[number]) :: {
    $m $[raw::Block] >> raw::map(->address:$at, ->length:4)
    raw::blend32(->block:$m, ->offset:0, ->count:1, ->color:$c % 16777216, ->alpha:$a)
}

def gfx::over($at $[number], $c $[number], $a $[number]) :: {
    if $a >= 255 :: {
        mem::put32($at, 4278190080 + $c % 16777216)
    } else if $a > 0 :: {
        gfx::blend($at, $c, $a)
    }
}

@unsafe
def gfx::wash($at $[number], $count $[number], $c $[number], $a $[number]) :: {
    if $count <= 0 :: {
        return
    }
    $m $[raw::Block] >> raw::map(->address:$at, ->length:$count * 4)
    raw::blend32(->block:$m, ->offset:0, ->count:$count, ->color:$c % 16777216, ->alpha:$a)
}

def gfx::span($at $[number], $count $[number], $c $[number], $a $[number]) :: {
    if $a > 0 :: {
        gfx::wash($at, $count, $c, calc::min(->a:$a, ->b:255))
    }
}

@unsafe
def gfx::fill($x $[number], $y $[number], $w $[number], $h $[number], $c $[number]) :: {
    $r = gfx::clipped($x, $y, $w, $h)
    $a = col::alpha($c)
    if box::empty($r) or $a ~ 0 :: {
        return
    }
    $width = box::w($r)
    $rows = box::h($r)
    $stride = $gfx_w * 4
    $m $[raw::Block] >> raw::map(->address:gfx::at(box::x($r), box::y($r)), ->length:($rows - 1) * $stride + $width * 4)
    $color = $c % 16777216
    $offset = 0
    for $row in 0 to $rows :: {
        raw::blend32(->block:$m, ->offset:$offset, ->count:$width, ->color:$color, ->alpha:$a)
        $offset += $stride
    }
}

def gfx::clamp01($v $[number]) -> $[number] :: {
    if $v < 0 :: {
        return 0
    }
    if $v > 1 :: {
        return 1
    }
    return $v
}

def gfx::distance($px $[number], $py $[number], $hw $[number], $hh $[number], $r $[number]) -> $[number] :: {
    $qx = calc::abs(->value:$px) - $hw + $r
    $qy = calc::abs(->value:$py) - $hh + $r
    $mx = calc::max(->a:$qx, ->b:0)
    $my = calc::max(->a:$qy, ->b:0)
    $inside = calc::min(->a:calc::max(->a:$qx, ->b:$qy), ->b:0)
    return calc::sqrt(->value:$mx * $mx + $my * $my) + $inside - $r
}

def gfx::cover($x $[number], $y $[number], $c $[number], $coverage $[number]) :: {
    $a = calc::trunc(->value:col::alpha($c) * $coverage + 0.5)
    if $a > 0 :: {
        gfx::over(gfx::at($x, $y), $c, $a)
    }
}

def gfx::shape_pixel($xx $[number], $yy $[number]) :: {
    $px = $xx + 0.5 - $sh_cx
    $py = $yy + 0.5 - $sh_cy
    $r = $sh_rbr
    if $px < 0 :: {
        if $py < 0 :: {
            $r = $sh_rtl
        } else :: {
            $r = $sh_rbl
        }
    } else if $py < 0 :: {
        $r = $sh_rtr
    }
    $d = gfx::distance($px, $py, $sh_hw, $sh_hh, $r)
    $outer = gfx::clamp01(0.5 - $d)
    if $outer <= 0 :: {
        return
    }
    if $sh_bw > 0 :: {
        $inner = gfx::clamp01(0.5 - ($d + $sh_bw))
        if $sh_fill >= 16777216 :: {
            gfx::cover($xx, $yy, $sh_fill, $outer)
        }
        gfx::cover($xx, $yy, $sh_border, $outer - $inner)
    } else :: {
        gfx::cover($xx, $yy, $sh_fill, $outer)
    }
}

def gfx::run($from $[number], $to $[number], $yy $[number]) :: {
    $xx = $from
    while $xx < $to :: {
        gfx::shape_pixel($xx, $yy)
        $xx += 1
    }
}

def gfx::shape($x $[number], $y $[number], $w $[number], $h $[number], $rtl $[number], $rtr $[number], $rbr $[number], $rbl $[number], $fill $[number], $bw $[number], $border $[number]) :: {
    $r = gfx::clipped($x, $y, $w, $h)
    if box::empty($r) :: {
        return
    }
    $left = box::x($r)
    $start = box::y($r)
    $x1 = $left + box::w($r)
    $stop = $start + box::h($r)
    $sh_cx = $x + $w * 0.5
    $sh_cy = $y + $h * 0.5
    $sh_hw = $w * 0.5
    $sh_hh = $h * 0.5
    $sh_rtl = $rtl
    $sh_rtr = $rtr
    $sh_rbr = $rbr
    $sh_rbl = $rbl
    $sh_bw = $bw
    $sh_fill = $fill
    $sh_border = $border
    $top = calc::max(->a:$rtl, ->b:$rtr)
    $bottom = calc::max(->a:$rbl, ->b:$rbr)
    $a = col::alpha($fill)
    for $yy in $start to $stop :: {
        $row = $yy - $y
        $side = 0
        if $row < $top :: {
            $side = $top
        } else if $row >= $h - $bottom :: {
            $side = $bottom
        }
        if $side < $bw :: {
            $side = $bw
        }
        if $row < $bw or $row >= $h - $bw :: {
            $side = $w
        }
        if $side * 2 >= $w :: {
            gfx::run($left, $x1, $yy)
        } else :: {
            $xa = $x + $side
            $xb = $x + $w - $side
            gfx::run($left, calc::min(->a:$xa, ->b:$x1), $yy)
            $sa = calc::max(->a:$xa, ->b:$left)
            $sb = calc::min(->a:$xb, ->b:$x1)
            if $sb > $sa and $a > 0 :: {
                gfx::span(gfx::at($sa, $yy), $sb - $sa, $fill, $a)
            }
            gfx::run(calc::max(->a:$xb, ->b:$left), $x1, $yy)
        }
    }
}

def gfx::round($x $[number], $y $[number], $w $[number], $h $[number], $r $[number], $c $[number]) :: {
    gfx::shape($x, $y, $w, $h, $r, $r, $r, $r, $c, 0, 0)
}

def gfx::round_border($x $[number], $y $[number], $w $[number], $h $[number], $r $[number], $fill $[number], $border $[number]) :: {
    gfx::shape($x, $y, $w, $h, $r, $r, $r, $r, $fill, 1, $border)
}

def gfx::circle($cx $[number], $cy $[number], $r $[number], $c $[number]) :: {
    gfx::shape($cx - $r, $cy - $r, 2 * $r, 2 * $r, $r, $r, $r, $r, $c, 0, 0)
}

@unsafe
def gfx::darken($at $[number], $from $[number], $to $[number], $px $[number], $py $[number], $hw $[number], $hh $[number], $r $[number], $inverse $[number], $strength $[number]) :: {
    if $to <= $from :: {
        return
    }
    $m $[raw::Block] >> raw::map(->address:$at, ->length:($to - $from) * 4)
    $qy = calc::abs(->value:$py) - $hh + $r
    $my = calc::max(->a:$qy, ->b:0)
    $offset = 0
    for $x in $from to $to :: {
        $qx = calc::abs(->value:$x + $px) - $hw + $r
        $mx = calc::max(->a:$qx, ->b:0)
        $d = calc::sqrt(->value:$mx * $mx + $my * $my) + calc::min(->a:calc::max(->a:$qx, ->b:$qy), ->b:0) - $r
        $t = calc::min(->a:calc::max(->a:$d * $inverse, ->b:0), ->b:1)
        $a = calc::trunc(->value:$strength * (1 - $t) * (1 - $t) + 0.5)
        if $a >= 255 :: {
            raw::store(->block:$m, ->offset:$offset, ->type:"u32", ->value:4278190080)
        } else if $a > 0 :: {
            $keep = 255 - $a
            for $k in 0 to 3 :: {
                $v = raw::load(->block:$m, ->offset:$offset + $k, ->type:"u8") * $keep + 128
                raw::store(->block:$m, ->offset:$offset + $k, ->type:"u8", ->value:calc::floor(->value:($v + calc::floor(->value:$v / 256)) / 256))
            }
            raw::store(->block:$m, ->offset:$offset + 3, ->type:"u8", ->value:255)
        }
        $offset += 4
    }
}

def gfx::shade($d $[number], $inverse $[number], $strength $[number]) -> $[number] :: {
    $t = calc::min(->a:calc::max(->a:$d * $inverse, ->b:0), ->b:1)
    return calc::trunc(->value:$strength * (1 - $t) * (1 - $t) + 0.5)
}

def gfx::shadow_row($from $[number], $to $[number], $yy $[number], $px $[number], $py $[number], $hw $[number], $hh $[number], $r $[number], $inverse $[number], $strength $[number]) :: {
    if $to <= $from :: {
        return
    }
    $qy = calc::abs(->value:$py) - $hh + $r
    $half = $hw - $r + calc::min(->a:$qy, ->b:0)
    $first = calc::max(->a:$from, ->b:calc::ceil(->value:0 - $px - $half))
    $last = calc::min(->a:$to, ->b:calc::floor(->value:$half - $px) + 1)
    if $half < 0 or $last <= $first :: {
        gfx::darken(gfx::at($from, $yy), $from, $to, $px, $py, $hw, $hh, $r, $inverse, $strength)
        return
    }
    gfx::darken(gfx::at($from, $yy), $from, $first, $px, $py, $hw, $hh, $r, $inverse, $strength)
    $alpha = gfx::shade($qy - $r, $inverse, $strength)
    gfx::span(gfx::at($first, $yy), $last - $first, 0, $alpha)
    gfx::darken(gfx::at($last, $yy), $last, $to, $px, $py, $hw, $hh, $r, $inverse, $strength)
}

@unsafe
def gfx::side_mask($offset $[number], $from $[number], $to $[number], $px $[number], $hw $[number], $r $[number], $inverse $[number], $strength $[number]) :: {
    if $to <= $from :: {
        return
    }
    $m $[raw::Block] >> raw::map(->address:$gfx_mask + $offset, ->length:$to - $from)
    for $x in $from to $to :: {
        $d = calc::abs(->value:$x + $px) - $hw
        raw::store(->block:$m, ->offset:$x - $from, ->type:"u8", ->value:calc::min(->a:gfx::shade($d, $inverse, $strength), ->b:255))
    }
}

@unsafe
def gfx::side_row($offset $[number], $from $[number], $to $[number], $yy $[number]) :: {
    if $to <= $from :: {
        return
    }
    $m $[raw::Block] >> raw::map(->address:gfx::at($from, $yy), ->length:($to - $from) * 4)
    $mask $[raw::Block] >> raw::map(->address:$gfx_mask + $offset, ->length:$to - $from)
    raw::mask32(->block:$m, ->offset:0, ->mask:$mask, ->mask_offset:0, ->count:$to - $from, ->color:0)
}

def gfx::shadow($x $[number], $y $[number], $w $[number], $h $[number], $r $[number], $blur $[number], $dy $[number], $strength $[number]) :: {
    $outer = gfx::clipped($x - $blur, $y - $blur + $dy, $w + 2 * $blur, $h + 2 * $blur)
    if box::empty($outer) :: {
        return
    }
    $left = box::x($outer)
    $start = box::y($outer)
    $right = $left + box::w($outer)
    $stop = $start + box::h($outer)
    $skip_left = $x + $r
    $skip_right = $x + $w - $r
    $skip_top = $y + $r
    $skip_bottom = $y + $h - $r
    $px = 0.5 - ($x + $w * 0.5)
    $cy = $y + $dy + $h * 0.5
    $hw = $w * 0.5
    $hh = $h * 0.5
    $inverse = 1 / $blur
    $end = calc::min(->a:$right, ->b:$skip_left)
    $begin = calc::max(->a:$left, ->b:$skip_right)
    $cached = $skip_right > $skip_left and $end - $left <= 1024 and $right - $begin <= 1024
    if $cached :: {
        gfx::side_mask(0, $left, $end, $px, $hw, $r, $inverse, $strength)
        gfx::side_mask(1024, $begin, $right, $px, $hw, $r, $inverse, $strength)
    }
    for $yy in $start to $stop :: {
        $py = $yy + 0.5 - $cy
        if $yy >= $skip_top and $yy < $skip_bottom and $skip_right > $skip_left :: {
            if $cached and calc::abs(->value:$py) - $hh + $r <= 0 - 1 :: {
                gfx::side_row(0, $left, $end, $yy)
                gfx::side_row(1024, $begin, $right, $yy)
            } else :: {
                gfx::darken(gfx::at($left, $yy), $left, $end, $px, $py, $hw, $hh, $r, $inverse, $strength)
                gfx::darken(gfx::at($begin, $yy), $begin, $right, $px, $py, $hw, $hh, $r, $inverse, $strength)
            }
        } else :: {
            gfx::shadow_row($left, $right, $yy, $px, $py, $hw, $hh, $r, $inverse, $strength)
        }
    }
}

def gfx::plot($x $[number], $y $[number], $c $[number], $coverage $[number]) :: {
    if $x < $gfx_cx or $y < $gfx_cy or $x >= $gfx_cx + $gfx_cw or $y >= $gfx_cy + $gfx_ch :: {
        return
    }
    gfx::cover($x, $y, $c, $coverage)
}

def gfx::line($x0 $[number], $y0 $[number], $x1 $[number], $y1 $[number], $c $[number]) :: {
    $steep = calc::abs(->value:$y1 - $y0) > calc::abs(->value:$x1 - $x0)
    $ax = $x0
    $ay = $y0
    $bx = $x1
    $by = $y1
    if $steep :: {
        $ax = $y0
        $ay = $x0
        $bx = $y1
        $by = $x1
    }
    if $ax > $bx :: {
        $t = $ax
        $ax = $bx
        $bx = $t
        $t = $ay
        $ay = $by
        $by = $t
    }
    $dx = $bx - $ax
    $grad = 1
    if $dx !~ 0 :: {
        $grad = ($by - $ay) / $dx
    }
    $x = calc::trunc(->value:$ax + 0.5)
    $last = calc::trunc(->value:$bx + 0.5)
    $y = $ay + $grad * ($x - $ax)
    while $x <= $last :: {
        $iy = calc::trunc(->value:$y)
        $f = $y - $iy
        if $steep :: {
            gfx::plot($iy, $x, $c, 1 - $f)
            gfx::plot($iy + 1, $x, $c, $f)
        } else :: {
            gfx::plot($x, $iy, $c, 1 - $f)
            gfx::plot($x, $iy + 1, $c, $f)
        }
        $y += $grad
        $x += 1
    }
}

@unsafe
def gfx::image_row($to $[number], $from $[number], $count $[number]) :: {
    $s $[raw::Block] >> raw::map(->address:$from, ->length:$count * 4)
    $d $[raw::Block] >> raw::map(->address:$to, ->length:$count * 4)
    $offset = 0
    $stop = $count * 4
    while $offset < $stop :: {
        $a = raw::load(->block:$s, ->offset:$offset + 3, ->type:"u8")
        if $a ~ 255 :: {
            raw::store(->block:$d, ->offset:$offset, ->type:"u32", ->value:raw::load(->block:$s, ->offset:$offset, ->type:"u32"))
        } else if $a > 0 :: {
            gfx::blend($to + $offset, raw::load(->block:$s, ->offset:$offset, ->type:"u32"), $a)
        }
        $offset += 4
    }
}

@unsafe
def gfx::tint_row($to $[number], $from $[number], $count $[number], $c $[number]) :: {
    $ca = col::alpha($c)
    $s $[raw::Block] >> raw::map(->address:$from, ->length:$count * 4)
    $offset = 0
    $stop = $count * 4
    while $offset < $stop :: {
        $a = raw::load(->block:$s, ->offset:$offset + 3, ->type:"u8")
        if $a > 0 :: {
            gfx::over($to + $offset, $c, calc::floor(->value:$a * $ca / 255))
        }
        $offset += 4
    }
}

def gfx::draw_image($img $[number], $x $[number], $y $[number], $mode $[number], $c $[number]) :: {
    $iw = mem::i32($img)
    $r = gfx::clipped($x, $y, $iw, mem::i32($img + 4))
    if box::empty($r) :: {
        return
    }
    $pixels = mem::u64($img + 8)
    $left = box::x($r)
    $width = box::w($r)
    $start = box::y($r)
    $stop = $start + box::h($r)
    for $yy in $start to $stop :: {
        $from = $pixels + (($yy - $y) * $iw + ($left - $x)) * 4
        $to = gfx::at($left, $yy)
        if $mode ~ 0 :: {
            gfx::image_row($to, $from, $width)
        } else if $mode ~ 1 :: {
            gfx::tint_row($to, $from, $width, $c)
        } else :: {
            mem::copy($to, $from, $width * 4)
        }
    }
}

def gfx::image($img $[number], $x $[number], $y $[number]) :: {
    gfx::draw_image($img, $x, $y, 0, 0)
}

def gfx::image_tint($img $[number], $x $[number], $y $[number], $c $[number]) :: {
    gfx::draw_image($img, $x, $y, 1, $c)
}

def gfx::copy_image($img $[number], $x $[number], $y $[number]) :: {
    gfx::draw_image($img, $x, $y, 2, 0)
}

def gfx::cursor_overlay($r $[number], $cursor $[number], $cx $[number], $cy $[number]) :: {
    if $cursor ~ 0 :: {
        return
    }
    $cw = mem::i32($cursor)
    $shape = box::new($cx, $cy, $cw, mem::i32($cursor + 4))
    $c = box::intersect(box::intersect($shape, $r), gfx::screen())
    if box::empty($c) or box::w($c) > 64 or box::h($c) > 64 :: {
        return
    }
    $left = box::x($c)
    $top = box::y($c)
    $width = box::w($c)
    $height = box::h($c)
    $pixels = mem::u64($cursor + 8)
    for $yy in 0 to $height :: {
        $row = $gfx_cursor + $yy * $width * 4
        mem::copy($row, gfx::at($left, $top + $yy), $width * 4)
        gfx::image_row($row, $pixels + (($top + $yy - $cy) * $cw + ($left - $cx)) * 4, $width)
    }
    os::blit($gfx_cursor, $width, $left, $top, $width, $height)
}

def gfx::present($r $[number], $cursor $[number], $cx $[number], $cy $[number]) :: {
    $c = box::intersect($r, gfx::screen())
    if box::empty($c) :: {
        return
    }
    os::blit(gfx::at(box::x($c), box::y($c)), $gfx_w, box::x($c), box::y($c), box::w($c), box::h($c))
    gfx::cursor_overlay($c, $cursor, $cx, $cy)
}

def gfx::shadow_text($font $[number], $size $[number], $x $[number], $y $[number], $value $[number], $c $[number], $shadow $[number]) :: {
    gfx::text($font, $size, $x + 1, $y + 1, $value, $shadow)
    gfx::text($font, $size, $x, $y, $value, $c)
}

def gfx::fallback_text($to $[number], $stride $[number], $x $[number], $y $[number], $value $[number], $c $[number]) :: {
    $index = 0
    while mem::u8($value + $index) !~ 0 :: {
        $ch = mem::u8($value + $index)
        if $ch < 32 or $ch > 127 :: {
            $ch = 63
        }
        $glyph = gfx::glyph($ch - 32)
        for $yy in 0 to 16 :: {
            $bits = mem::u8($glyph + $yy)
            for $xx in 0 to 8 :: {
                if raw::bit_and(->a:$bits, ->b:raw::shift_right(->value:128, ->bits:$xx)) !~ 0 :: {
                    mem::put32($to + (($y + $yy) * $stride + $x + $index * 8 + $xx) * 4, $c)
                }
            }
        }
        $index += 1
    }
}
