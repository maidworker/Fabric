^ PNG decoding (zlib inflate, scanline filters) and image resampling.

$z_in = 0
$z_len = 0
$z_pos = 0
$z_buf = 0
$z_cnt = 0
$z_out = 0
$z_cap = 0
$z_n = 0
$z_err = false
$z_lengths = 0
$z_offsets = 0
$z_lit = 0
$z_dist = 0
$z_code = 0

$rs_a = 0
$rs_r = 0
$rs_g = 0
$rs_b = 0

def img::new($w $[number], $h $[number]) -> $[number] :: {
    if $w <= 0 or $h <= 0 :: {
        return 0
    }
    $image = heap::alloc(16)
    if $image ~ 0 :: {
        return 0
    }
    $pixels = heap::alloc($w * $h * 4)
    if $pixels ~ 0 :: {
        heap::free($image)
        return 0
    }
    mem::puti($image, $w)
    mem::puti($image + 4, $h)
    mem::put64($image + 8, $pixels)
    return $image
}

def img::free($image $[number]) :: {
    if $image ~ 0 :: {
        return
    }
    heap::free(mem::u64($image + 8))
    heap::free($image)
}

def png::bits($need $[number]) -> $[number] :: {
    $v = $z_buf
    while $z_cnt < $need :: {
        if $z_pos >= $z_len :: {
            $z_err = true
            return 0
        }
        $v += mem::u8($z_in + $z_pos) * raw::shift_left(->value:1, ->bits:$z_cnt)
        $z_pos += 1
        $z_cnt += 8
    }
    $unit = raw::shift_left(->value:1, ->bits:$need)
    $z_buf = calc::floor(->value:$v / $unit)
    $z_cnt -= $need
    return $v - $z_buf * $unit
}

def png::build($table $[number], $lengths $[number], $n $[number]) :: {
    mem::fill($table, 0, 64)
    for $i in 0 to $n :: {
        $slot = $table + mem::u8($lengths + $i) * 4
        mem::puti($slot, mem::i32($slot) + 1)
    }
    mem::puti($z_offsets + 4, 0)
    for $i in 1 to 15 :: {
        mem::puti($z_offsets + ($i + 1) * 4, mem::i32($z_offsets + $i * 4) + mem::i32($table + $i * 4))
    }
    for $i in 0 to $n :: {
        $length = mem::u8($lengths + $i)
        if $length !~ 0 :: {
            $slot = $z_offsets + $length * 4
            $at = mem::i32($slot)
            mem::puti($table + 64 + $at * 4, $i)
            mem::puti($slot, $at + 1)
        }
    }
}

def png::symbol($table $[number]) -> $[number] :: {
    $code = 0
    $first = 0
    $index = 0
    for $length in 1 to 16 :: {
        if $z_cnt ~ 0 :: {
            if $z_pos >= $z_len :: {
                $z_err = true
                return -1
            }
            $z_buf = mem::u8($z_in + $z_pos)
            $z_pos += 1
            $z_cnt = 8
        }
        $half = calc::floor(->value:$z_buf / 2)
        $code += $z_buf - 2 * $half
        $z_buf = $half
        $z_cnt -= 1
        $count = mem::i32($table + $length * 4)
        if $code - $count < $first :: {
            return mem::i32($table + 64 + ($index + $code - $first) * 4)
        }
        $index += $count
        $first = ($first + $count) * 2
        $code *= 2
    }
    return -1
}

def png::length_extra($s $[number]) -> $[number] :: {
    if $s < 8 or $s ~ 28 :: {
        return 0
    }
    return calc::floor(->value:$s / 4) - 1
}

def png::length_base($s $[number]) -> $[number] :: {
    if $s < 8 :: {
        return 3 + $s
    }
    if $s ~ 28 :: {
        return 258
    }
    return 3 + (4 + $s % 4) * raw::shift_left(->value:1, ->bits:png::length_extra($s))
}

def png::distance_extra($s $[number]) -> $[number] :: {
    if $s < 4 :: {
        return 0
    }
    return calc::floor(->value:$s / 2) - 1
}

def png::distance_base($s $[number]) -> $[number] :: {
    if $s < 4 :: {
        return 1 + $s
    }
    return 1 + (2 + $s % 2) * raw::shift_left(->value:1, ->bits:png::distance_extra($s))
}

def png::match($length $[number], $back $[number]) :: {
    $to = $z_out + $z_n
    if $back >= $length :: {
        mem::copy($to, $to - $back, $length)
    } else :: {
        for $i in 0 to $length :: {
            mem::put8($to + $i, mem::u8($to + $i - $back))
        }
    }
    $z_n += $length
}

def png::codes($lit $[number], $dist $[number]) -> $[bool] :: {
    while true :: {
        $s = png::symbol($lit)
        if $s < 0 :: {
            return false
        }
        if $s < 256 :: {
            if $z_n >= $z_cap :: {
                return false
            }
            mem::put8($z_out + $z_n, $s)
            $z_n += 1
        } else if $s ~ 256 :: {
            return true
        } else :: {
            $s -= 257
            if $s >= 29 :: {
                return false
            }
            $length = png::length_base($s) + png::bits(png::length_extra($s))
            $d = png::symbol($dist)
            if $d < 0 or $d >= 30 :: {
                return false
            }
            $back = png::distance_base($d) + png::bits(png::distance_extra($d))
            if $z_err or $back > $z_n or $z_n + $length > $z_cap :: {
                return false
            }
            png::match($length, $back)
        }
    }
    return false
}

@unsafe
def png::order($i $[number]) -> $[number] :: {
    $order $[raw::Block] >> raw::static(->text:"\u{10}\u{11}\u{12}\u{0}\u{8}\u{7}\u{9}\u{6}\u{a}\u{5}\u{b}\u{4}\u{c}\u{3}\u{d}\u{2}\u{e}\u{1}\u{f}")
    return raw::load(->block:$order, ->offset:$i, ->type:"u8")
}

def png::lengths($total $[number]) -> $[bool] :: {
    $index = 0
    while $index < $total :: {
        $s = png::symbol($z_code)
        if $s < 0 :: {
            return false
        }
        if $s < 16 :: {
            mem::put8($z_lengths + $index, $s)
            $index += 1
        } else :: {
            $previous = 0
            $repeat = 0
            if $s ~ 16 :: {
                if $index ~ 0 :: {
                    return false
                }
                $previous = mem::u8($z_lengths + $index - 1)
                $repeat = 3 + png::bits(2)
            } else if $s ~ 17 :: {
                $repeat = 3 + png::bits(3)
            } else :: {
                $repeat = 11 + png::bits(7)
            }
            if $index + $repeat > $total :: {
                return false
            }
            mem::fill($z_lengths + $index, $previous, $repeat)
            $index += $repeat
        }
    }
    return true
}

def png::dynamic() -> $[bool] :: {
    $nlen = png::bits(5) + 257
    $ndist = png::bits(5) + 1
    $ncode = png::bits(4) + 4
    if $z_err or $nlen > 286 or $ndist > 30 :: {
        return false
    }
    mem::fill($z_lengths, 0, 19)
    for $i in 0 to $ncode :: {
        mem::put8($z_lengths + png::order($i), png::bits(3))
    }
    png::build($z_code, $z_lengths, 19)
    if not png::lengths($nlen + $ndist) :: {
        return false
    }
    png::build($z_lit, $z_lengths, $nlen)
    png::build($z_dist, $z_lengths + $nlen, $ndist)
    return png::codes($z_lit, $z_dist)
}

def png::fixed() -> $[bool] :: {
    mem::fill($z_lengths, 8, 144)
    mem::fill($z_lengths + 144, 9, 112)
    mem::fill($z_lengths + 256, 7, 24)
    mem::fill($z_lengths + 280, 8, 8)
    png::build($z_lit, $z_lengths, 288)
    mem::fill($z_lengths, 5, 30)
    png::build($z_dist, $z_lengths, 30)
    return png::codes($z_lit, $z_dist)
}

def png::stored() -> $[bool] :: {
    $z_buf = 0
    $z_cnt = 0
    if $z_pos + 4 > $z_len :: {
        return false
    }
    $length = mem::u8($z_in + $z_pos) + mem::u8($z_in + $z_pos + 1) * 256
    $z_pos += 4
    if $z_pos + $length > $z_len or $z_n + $length > $z_cap :: {
        return false
    }
    mem::copy($z_out + $z_n, $z_in + $z_pos, $length)
    $z_pos += $length
    $z_n += $length
    return true
}

def png::blocks() -> $[bool] :: {
    $last = 0
    while $last ~ 0 :: {
        $last = png::bits(1)
        $type = png::bits(2)
        if $z_err :: {
            return false
        }
        $ok = false
        if $type ~ 0 :: {
            $ok = png::stored()
        } else if $type ~ 1 :: {
            $ok = png::fixed()
        } else if $type ~ 2 :: {
            $ok = png::dynamic()
        }
        if not $ok :: {
            return false
        }
    }
    return $z_n ~ $z_cap
}

def png::inflate($input $[number], $length $[number], $out $[number], $capacity $[number]) -> $[bool] :: {
    if $length < 2 :: {
        return false
    }
    $z_in = $input
    $z_len = $length
    $z_pos = 2
    $z_buf = 0
    $z_cnt = 0
    $z_out = $out
    $z_cap = $capacity
    $z_n = 0
    $z_err = false
    $scratch = heap::alloc(4096)
    if $scratch ~ 0 :: {
        return false
    }
    $z_lengths = $scratch
    $z_offsets = $scratch + 320
    $z_code = $scratch + 384
    $z_dist = $scratch + 1600
    $z_lit = $scratch + 2816
    $ok = png::blocks()
    heap::free($scratch)
    return $ok
}

def png::be32($p $[number]) -> $[number] :: {
    return mem::u8($p) * 16777216 + mem::u8($p + 1) * 65536 + mem::u8($p + 2) * 256 + mem::u8($p + 3)
}

def png::paeth($a $[number], $b $[number], $c $[number]) -> $[number] :: {
    $p = $a + $b - $c
    $pa = calc::abs(->value:$p - $a)
    $pb = calc::abs(->value:$p - $b)
    $pc = calc::abs(->value:$p - $c)
    if $pa <= $pb and $pa <= $pc :: {
        return $a
    }
    if $pb <= $pc :: {
        return $b
    }
    return $c
}

@unsafe
def png::unfilter($data $[number], $h $[number], $stride $[number], $bpp $[number]) :: {
    $m $[raw::Block] >> raw::map(->address:$data, ->length:($stride + 1) * $h)
    for $y in 0 to $h :: {
        $row = $y * ($stride + 1)
        $filter = raw::load(->block:$m, ->offset:$row, ->type:"u8")
        if $filter >= 1 and $filter <= 4 :: {
            for $i in 0 to $stride :: {
                $at = $row + 1 + $i
                $a = 0
                $b = 0
                $c = 0
                if $i >= $bpp :: {
                    $a = raw::load(->block:$m, ->offset:$at - $bpp, ->type:"u8")
                }
                if $y > 0 :: {
                    $b = raw::load(->block:$m, ->offset:$at - $stride - 1, ->type:"u8")
                    if $i >= $bpp :: {
                        $c = raw::load(->block:$m, ->offset:$at - $stride - 1 - $bpp, ->type:"u8")
                    }
                }
                $add = $a
                if $filter ~ 2 :: {
                    $add = $b
                } else if $filter ~ 3 :: {
                    $add = calc::floor(->value:($a + $b) / 2)
                } else if $filter ~ 4 :: {
                    $add = png::paeth($a, $b, $c)
                }
                $sum = raw::load(->block:$m, ->offset:$at, ->type:"u8") + $add
                if $sum >= 256 :: {
                    $sum -= 256
                }
                raw::store(->block:$m, ->offset:$at, ->type:"u8", ->value:$sum)
            }
        }
    }
}

def png::convert_row($from $[number], $to $[number], $w $[number], $bpp $[number], $step $[number], $ctype $[number], $palette $[number]) :: {
    for $x in 0 to $w :: {
        $p = $from + $x * $bpp
        $r = mem::u8($p)
        $g = $r
        $b = $r
        $a = 255
        if $ctype ~ 4 :: {
            $a = mem::u8($p + $step)
        } else if $ctype ~ 2 or $ctype ~ 6 :: {
            $g = mem::u8($p + $step)
            $b = mem::u8($p + 2 * $step)
            if $ctype ~ 6 :: {
                $a = mem::u8($p + 3 * $step)
            }
        } else if $ctype ~ 3 :: {
            $entry = $r
            $r = mem::u8($palette + $entry * 3)
            $g = mem::u8($palette + $entry * 3 + 1)
            $b = mem::u8($palette + $entry * 3 + 2)
            $a = mem::u8($palette + 768 + $entry)
        }
        mem::put32($to + $x * 4, col::argb($a, $r, $g, $b))
    }
}

def png::channels($ctype $[number]) -> $[number] :: {
    if $ctype ~ 0 or $ctype ~ 3 :: {
        return 1
    }
    if $ctype ~ 2 :: {
        return 3
    }
    if $ctype ~ 4 :: {
        return 2
    }
    if $ctype ~ 6 :: {
        return 4
    }
    return 0
}

def png::image($idat $[number], $idat_len $[number], $w $[number], $h $[number], $depth $[number], $ctype $[number], $palette $[number]) -> $[number] :: {
    $channels = png::channels($ctype)
    if $idat ~ 0 or $w ~ 0 or $h ~ 0 or $w > 4096 or $h > 4096 or $channels ~ 0 :: {
        return 0
    }
    if ($depth !~ 8 and $depth !~ 16) or ($ctype ~ 3 and $depth !~ 8) :: {
        return 0
    }
    $step = $depth / 8
    $bpp = $channels * $step
    $stride = $w * $bpp
    $size = ($stride + 1) * $h
    $data = heap::alloc($size)
    if $data ~ 0 :: {
        return 0
    }
    $image = 0
    if png::inflate($idat, $idat_len, $data, $size) :: {
        png::unfilter($data, $h, $stride, $bpp)
        $image = img::new($w, $h)
    }
    if $image !~ 0 :: {
        $pixels = mem::u64($image + 8)
        for $y in 0 to $h :: {
            png::convert_row($data + $y * ($stride + 1) + 1, $pixels + $y * $w * 4, $w, $bpp, $step, $ctype, $palette)
        }
    }
    heap::free($data)
    return $image
}

def png::signed($d $[number]) -> $[bool] :: {
    return png::be32($d) ~ 2303741511 and png::be32($d + 4) ~ 218765834
}

def png::decode($d $[number], $n $[number]) -> $[number] :: {
    if $n < 33 or not png::signed($d) :: {
        return 0
    }
    $w = 0
    $h = 0
    $depth = 0
    $ctype = 0
    $palette = mem::new(1024)
    if $palette ~ 0 :: {
        return 0
    }
    mem::fill($palette + 768, 255, 256)
    $idat = 0
    $idat_len = 0
    $pos = 8
    $done = false
    $bad = false
    while not $done and $pos + 12 <= $n :: {
        $length = png::be32($d + $pos)
        $type = png::be32($d + $pos + 4)
        $body = $d + $pos + 8
        if $pos + 12 + $length > $n :: {
            $done = true
        } else if $type ~ 1229472850 and $length >= 13 :: {
            $w = png::be32($body)
            $h = png::be32($body + 4)
            $depth = mem::u8($body + 8)
            $ctype = mem::u8($body + 9)
            if mem::u8($body + 12) !~ 0 :: {
                $bad = true
                $done = true
            }
        } else if $type ~ 1347179589 :: {
            mem::copy($palette, $body, calc::min(->a:$length, ->b:768))
        } else if $type ~ 1951551059 and $ctype ~ 3 :: {
            mem::copy($palette + 768, $body, calc::min(->a:$length, ->b:256))
        } else if $type ~ 1229209940 :: {
            $grown = heap::alloc($idat_len + $length)
            if $grown ~ 0 :: {
                $bad = true
                $done = true
            } else :: {
                if $idat !~ 0 :: {
                    mem::copy($grown, $idat, $idat_len)
                    heap::free($idat)
                }
                mem::copy($grown + $idat_len, $body, $length)
                $idat = $grown
                $idat_len += $length
            }
        } else if $type ~ 1229278788 :: {
            $done = true
        }
        $pos += 12 + $length
    }
    $image = 0
    if not $bad :: {
        $image = png::image($idat, $idat_len, $w, $h, $depth, $ctype, $palette)
    }
    heap::free($idat)
    heap::free($palette)
    return $image
}

@unsafe
def img::tap($at $[number], $weight $[number]) :: {
    $m $[raw::Block] >> raw::map(->address:$at, ->length:4)
    $a = raw::load(->block:$m, ->offset:3, ->type:"u8") * $weight
    $rs_a += $a
    $rs_r += raw::load(->block:$m, ->offset:2, ->type:"u8") * $a
    $rs_g += raw::load(->block:$m, ->offset:1, ->type:"u8") * $a
    $rs_b += raw::load(->block:$m, ->offset:0, ->type:"u8") * $a
}

def img::sample($pixels $[number], $sw $[number], $sh $[number], $fx $[number], $fy $[number]) :: {
    $x0 = calc::trunc(->value:$fx)
    $y0 = calc::trunc(->value:$fy)
    if $fx < 0 :: {
        $x0 = 0
        $fx = 0
    }
    if $fy < 0 :: {
        $y0 = 0
        $fy = 0
    }
    $tx = $fx - $x0
    $ty = $fy - $y0
    $x1 = $x0 + 1
    $y1 = $y0 + 1
    if $x0 >= $sw :: {
        $x0 = $sw - 1
        $tx = 0
    }
    if $x1 >= $sw :: {
        $x1 = $sw - 1
    }
    if $y0 >= $sh :: {
        $y0 = $sh - 1
        $ty = 0
    }
    if $y1 >= $sh :: {
        $y1 = $sh - 1
    }
    $top = $pixels + $y0 * $sw * 4
    $bottom = $pixels + $y1 * $sw * 4
    img::tap($top + $x0 * 4, (1 - $tx) * (1 - $ty))
    img::tap($top + $x1 * 4, $tx * (1 - $ty))
    img::tap($bottom + $x0 * 4, (1 - $tx) * $ty)
    img::tap($bottom + $x1 * 4, $tx * $ty)
}

def img::average($inverse $[number]) -> $[number] :: {
    if $rs_a <= 0.0001 :: {
        return 0
    }
    $a = calc::min(->a:calc::trunc(->value:$rs_a * $inverse + 0.5), ->b:255)
    $r = calc::min(->a:calc::trunc(->value:$rs_r / $rs_a + 0.5), ->b:255)
    $g = calc::min(->a:calc::trunc(->value:$rs_g / $rs_a + 0.5), ->b:255)
    $b = calc::min(->a:calc::trunc(->value:$rs_b / $rs_a + 0.5), ->b:255)
    return col::argb($a, $r, $g, $b)
}

def img::taps($scale $[number]) -> $[number] :: {
    return calc::max(->a:1, ->b:calc::min(->a:calc::ceil(->value:$scale), ->b:4))
}

def img::resample($src $[number], $cx $[number], $cy $[number], $cw $[number], $ch $[number], $w $[number], $h $[number]) -> $[number] :: {
    $dst = img::new($w, $h)
    if $dst ~ 0 :: {
        return 0
    }
    $sx = $cw / $w
    $sy = $ch / $h
    $kx = img::taps($sx)
    $ky = img::taps($sy)
    $inverse = 1 / ($kx * $ky)
    $source = mem::u64($src + 8)
    $iw = mem::i32($src)
    $ih = mem::i32($src + 4)
    $out = mem::u64($dst + 8)
    for $y in 0 to $h :: {
        for $x in 0 to $w :: {
            $rs_a = 0
            $rs_r = 0
            $rs_g = 0
            $rs_b = 0
            for $j in 0 to $ky :: {
                $fy = $cy + ($y + ($j + 0.5) / $ky) * $sy - 0.5
                for $i in 0 to $kx :: {
                    img::sample($source, $iw, $ih, $cx + ($x + ($i + 0.5) / $kx) * $sx - 0.5, $fy)
                }
            }
            mem::put32($out, img::average($inverse))
            $out += 4
        }
    }
    return $dst
}

def img::resize($src $[number], $w $[number], $h $[number]) -> $[number] :: {
    return img::resample($src, 0, 0, mem::i32($src), mem::i32($src + 4), $w, $h)
}

def img::cover($src $[number], $w $[number], $h $[number]) -> $[number] :: {
    $iw = mem::i32($src)
    $ih = mem::i32($src + 4)
    $scale = calc::max(->a:$w / $iw, ->b:$h / $ih)
    $cw = $w / $scale
    $ch = $h / $scale
    return img::resample($src, ($iw - $cw) * 0.5, ($ih - $ch) * 0.5, $cw, $ch, $w, $h)
}
