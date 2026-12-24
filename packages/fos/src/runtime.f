^ FOS ABI foundation.
^ All records use explicit-width scalar storage and C-compatible natural alignment.
^ Pass record addresses as raw::Block; do not pass these records by value in freestanding code.

@size(16)
struct FosRect :: {
    $x $[i32]
    $y $[i32]
    $width $[i32]
    $height $[i32]
}

@size(4)
struct FosColor :: {
    $r $[u8]
    $g $[u8]
    $b $[u8]
    $a $[u8]
}

@align(8)
@size(40)
struct FosWindow :: {
    $id $[u32]
    $x $[i32]
    $y $[i32]
    $width $[u32]
    $height $[u32]
    $flags $[u32]
    $surface_ptr $[u64]
    $userdata_ptr $[u64]
}

@size(24)
struct FosTheme :: {
    $background $[u32]
    $surface $[u32]
    $surface_alt $[u32]
    $foreground $[u32]
    $muted $[u32]
    $accent $[u32]
}

@align(8)
@size(40)
struct FosAppEntry :: {
    $name_ptr $[u64]
    $icon_ptr $[u64]
    $launch_fn $[u64]
    $event_fn $[u64]
    $flags $[u32]
    $reserved $[u32]
}

@align(8)
@size(72)
struct FosApi :: {
    $version $[u32]
    $size $[u32]
    $write $[u64]
    $fill $[u64]
    $copy $[u64]
    $draw_rect $[u64]
    $draw_text $[u64]
    $invalidate $[u64]
    $register_app $[u64]
    $request_exit $[u64]
}

def fos::rect_set($rect $[raw::Block], $x $[number], $y $[number], $width $[number], $height $[number]) :: {
    FosRect::set_x($rect, 0, $x)
    FosRect::set_y($rect, 0, $y)
    FosRect::set_width($rect, 0, $width)
    FosRect::set_height($rect, 0, $height)
}

def fos::rect_contains($rect $[raw::Block], $x $[number], $y $[number]) -> $[bool] :: {
    $rx = FosRect::get_x($rect, 0)
    $ry = FosRect::get_y($rect, 0)
    $rw = FosRect::get_width($rect, 0)
    $rh = FosRect::get_height($rect, 0)
    if $rw <= 0 or $rh <= 0 :: {
        return false
    }
    return $x >= $rx and $y >= $ry and $x < $rx + $rw and $y < $ry + $rh
}

def fos::rect_intersects($a $[raw::Block], $b $[raw::Block]) -> $[bool] :: {
    $ax = FosRect::get_x($a, 0)
    $ay = FosRect::get_y($a, 0)
    $aw = FosRect::get_width($a, 0)
    $ah = FosRect::get_height($a, 0)
    $bx = FosRect::get_x($b, 0)
    $by = FosRect::get_y($b, 0)
    $bw = FosRect::get_width($b, 0)
    $bh = FosRect::get_height($b, 0)
    if $aw <= 0 or $ah <= 0 or $bw <= 0 or $bh <= 0 :: {
        return false
    }
    return $ax < $bx + $bw and $bx < $ax + $aw and $ay < $by + $bh and $by < $ay + $ah
}

def fos::window_set_bounds($window $[raw::Block], $x $[number], $y $[number], $width $[number], $height $[number]) :: {
    FosWindow::set_x($window, 0, $x)
    FosWindow::set_y($window, 0, $y)
    FosWindow::set_width($window, 0, $width)
    FosWindow::set_height($window, 0, $height)
}

def fos::window_is_visible($window $[raw::Block]) -> $[bool] :: {
    return FosWindow::get_flags($window, 0) % 2 == 1
}

def fos::color_argb32($color $[raw::Block]) -> $[number] :: {
    $r = FosColor::get_r($color, 0)
    $g = FosColor::get_g($color, 0)
    $b = FosColor::get_b($color, 0)
    $a = FosColor::get_a($color, 0)
    return $a * 16777216 + $r * 65536 + $g * 256 + $b
}

def fos::rect_bytes() -> $[number] :: {
    return FosRect::sizeof()
}

def fos::window_bytes() -> $[number] :: {
    return FosWindow::sizeof()
}

def fos::app_entry_bytes() -> $[number] :: {
    return FosAppEntry::sizeof()
}

def fos::color_bytes() -> $[number] :: {
    return FosColor::sizeof()
}

def fos::theme_bytes() -> $[number] :: {
    return FosTheme::sizeof()
}

def fos::memory_copy($destination $[raw::Block], $source $[raw::Block], $length $[number]) :: {
    raw::copy(->from:$source, ->from_offset:0, ->to:$destination, ->to_offset:0, ->length:$length)
}

def fos::memory_fill($destination $[raw::Block], $length $[number], $value $[number]) :: {
    raw::fill(->block:$destination, ->offset:0, ->length:$length, ->value:$value)
}

def fos::api_bytes() -> $[number] :: {
    return FosApi::sizeof()
}


^ Exact FOS desktop ABI records consumed by the window manager and widget registry.
@align(8)
@size(56)
struct FosDesktopWindow :: {
    $app $[i32]
    $x $[i32]
    $y $[i32]
    $width $[i32]
    $height $[i32]
    $open $[i32]
    $minimized $[i32]
    $maximized $[i32]
    $restore_x $[i32]
    $restore_y $[i32]
    $restore_width $[i32]
    $restore_height $[i32]
    $opened_ms $[u64]
}

@size(24)
struct FosWidgetRecord :: {
    $owner $[i32]
    $id $[i32]
    $bounds_x $[i32]
    $bounds_y $[i32]
    $bounds_width $[i32]
    $bounds_height $[i32]
}

def fos::desktop_window_bytes() -> $[number] :: {
    return FosDesktopWindow::sizeof()
}

def fos::widget_record_bytes() -> $[number] :: {
    return FosWidgetRecord::sizeof()
}


^ Freestanding memory primitives. Pointer parameters and results use the native x86-64 pointer ABI.

@export("fabric_memcpy")
@unsafe
def fos::memcpy($to $[raw::Block], $from $[raw::Block], $length $[number]) :: {
    $index = 0
    while $index < $length :: {
        $byte = raw::load(->block:$from, ->offset:$index, ->type:"u8")
        raw::store(->block:$to, ->offset:$index, ->type:"u8", ->value:$byte)
        $index += 1
    }
}

@export("fabric_memmove")
@unsafe
def fos::memmove($to $[raw::Block], $from $[raw::Block], $length $[number]) :: {
    raw::copy(->from:$from, ->from_offset:0, ->to:$to, ->to_offset:0, ->length:$length)
}

@export("fabric_memset")
@unsafe
def fos::memset($to $[raw::Block], $value $[number], $length $[number]) :: {
    $byte = $value % 256
    if $byte < 0 :: {
        $byte += 256
    }
    $index = 0
    while $index < $length :: {
        raw::store(->block:$to, ->offset:$index, ->type:"u8", ->value:$byte)
        $index += 1
    }
}

@export("fabric_memcmp")
@unsafe
def fos::memcmp($a $[raw::Block], $b $[raw::Block], $length $[number]) -> $[number] :: {
    $index = 0
    while $index < $length :: {
        $av = raw::load(->block:$a, ->offset:$index, ->type:"u8")
        $bv = raw::load(->block:$b, ->offset:$index, ->type:"u8")
        if $av < $bv :: {
            return -1
        }
        if $av > $bv :: {
            return 1
        }
        $index += 1
    }
    return 0
}


^ Freestanding byte-string primitives. The C adapter supplies the ordinary libc ABI.

@export("fabric_strlen")
@unsafe
def fos::strlen($text $[raw::Block]) -> $[number] :: {
    $length = 0
    while $length < 1048576 :: {
        if raw::load(->block:$text, ->offset:$length, ->type:"u8") == 0 :: {
            return $length
        }
        $length += 1
    }
    return $length
}

@export("fabric_strcmp")
@unsafe
def fos::strcmp($a $[raw::Block], $b $[raw::Block]) -> $[number] :: {
    $index = 0
    while $index < 1048576 :: {
        $av = raw::load(->block:$a, ->offset:$index, ->type:"u8")
        $bv = raw::load(->block:$b, ->offset:$index, ->type:"u8")
        if $av !~ $bv :: {
            return $av - $bv
        }
        if $av == 0 :: {
            return 0
        }
        $index += 1
    }
    return 0
}

@export("fabric_strncmp")
@unsafe
def fos::strncmp($a $[raw::Block], $b $[raw::Block], $limit $[number]) -> $[number] :: {
    if $limit <= 0 :: {
        return 0
    }
    if $limit > 1048576 :: {
        $limit = 1048576
    }
    $index = 0
    while $index < $limit :: {
        $av = raw::load(->block:$a, ->offset:$index, ->type:"u8")
        $bv = raw::load(->block:$b, ->offset:$index, ->type:"u8")
        if $av !~ $bv :: {
            return $av - $bv
        }
        if $av == 0 :: {
            return 0
        }
        $index += 1
    }
    return 0
}


^ Bounded FOS size formatting. The general variadic kfmt remains a small C ABI adapter.

@unsafe
def fos::fmt_put_char($buffer $[raw::Block], $capacity $[number], $position $[number], $value $[number]) -> $[number] :: {
    if $position + 1 < $capacity :: {
        raw::store(->block:$buffer, ->offset:$position, ->type:"u8", ->value:$value)
        return $position + 1
    }
    return $position
}

def fos::fmt_put_text($buffer $[raw::Block], $capacity $[number], $position $[number], $source $[raw::Block]) -> $[number] :: {
    $length = raw::size(->block:$source)
    $index = 0
    $at = $position
    while $index < $length and $at + 1 < $capacity :: {
        $value = raw::load(->block:$source, ->offset:$index, ->type:"u8")
        raw::store(->block:$buffer, ->offset:$at, ->type:"u8", ->value:$value)
        $index += 1
        $at += 1
    }
    return $at
}

def fos::fmt_put_uint($buffer $[raw::Block], $capacity $[number], $position $[number], $value $[number]) -> $[number] :: {
    $divisor = 1
    $probe = $value
    while $probe >= 10 :: {
        $probe = ($probe - $probe % 10) / 10
        $divisor *= 10
    }
    $at = $position
    while $divisor >= 1 :: {
        $digit = ($value - $value % $divisor) / $divisor
        $at = fos::fmt_put_char($buffer, $capacity, $at, 48 + $digit)
        $value = $value % $divisor
        $divisor = $divisor / 10
    }
    return $at
}

def fos::fmt_finish($buffer $[raw::Block], $capacity $[number], $position $[number]) :: {
    if $capacity > 0 :: {
        $at = $position
        if $at >= $capacity :: {
            $at = $capacity - 1
        }
        raw::store(->block:$buffer, ->offset:$at, ->type:"u8", ->value:0)
    }
}

@export("fabric_fmt_kib")
@unsafe
def fos::fmt_kib($buffer $[raw::Block], $capacity $[number], $kib $[number]) :: {
    if $capacity <= 0 :: {
        return
    }
    $position = 0
    if $kib >= 1048576 :: {
        $scaled = $kib * 10
        $tenths = ($scaled - $scaled % 1048576) / 1048576
        $whole = ( $tenths - $tenths % 10 ) / 10
        $decimal = $tenths % 10
        $position = fos::fmt_put_uint($buffer, $capacity, $position, $whole)
        $position = fos::fmt_put_char($buffer, $capacity, $position, 46)
        $position = fos::fmt_put_uint($buffer, $capacity, $position, $decimal)
        $suffix $[raw::Block] >> raw::static(->text:" GiB")
        $position = fos::fmt_put_text($buffer, $capacity, $position, $suffix)
    } else if $kib >= 1024 :: {
        $scaled = $kib * 10
        $tenths = ($scaled - $scaled % 1024) / 1024
        $whole = ($tenths - $tenths % 10) / 10
        $decimal = $tenths % 10
        $position = fos::fmt_put_uint($buffer, $capacity, $position, $whole)
        $position = fos::fmt_put_char($buffer, $capacity, $position, 46)
        $position = fos::fmt_put_uint($buffer, $capacity, $position, $decimal)
        $suffix $[raw::Block] >> raw::static(->text:" MiB")
        $position = fos::fmt_put_text($buffer, $capacity, $position, $suffix)
    } else :: {
        $position = fos::fmt_put_uint($buffer, $capacity, $position, $kib)
        $suffix $[raw::Block] >> raw::static(->text:" KiB")
        $position = fos::fmt_put_text($buffer, $capacity, $position, $suffix)
    }
    fos::fmt_finish($buffer, $capacity, $position)
}

@export("fabric_fmt_size")
@unsafe
def fos::fmt_size($buffer $[raw::Block], $capacity $[number], $bytes $[number]) :: {
    if $capacity <= 0 :: {
        return
    }
    if $bytes >= 1048576 :: {
        $kib = ($bytes - $bytes % 1024) / 1024
        fos::fmt_kib($buffer, $capacity, $kib)
        return
    }
    $position = 0
    if $bytes >= 1024 :: {
        $rounded = $bytes + 512
        $kib = ($rounded - $rounded % 1024) / 1024
        $position = fos::fmt_put_uint($buffer, $capacity, $position, $kib)
        $suffix $[raw::Block] >> raw::static(->text:" KiB")
        $position = fos::fmt_put_text($buffer, $capacity, $position, $suffix)
    } else :: {
        $position = fos::fmt_put_uint($buffer, $capacity, $position, $bytes)
        $suffix $[raw::Block] >> raw::static(->text:" B")
        $position = fos::fmt_put_text($buffer, $capacity, $position, $suffix)
    }
    fos::fmt_finish($buffer, $capacity, $position)
}


^ Window geometry operations shared by the FOS desktop and Fabric runtime.
^ Window is the C-compatible 56-byte FOS Window record.

@export("fabric_wm_drag")
@unsafe
def fos::wm_drag($window $[raw::Block], $arguments $[raw::Block]) :: {
    $mouse_x = raw::load(->block:$arguments, ->offset:0, ->type:"i32")
    $mouse_y = raw::load(->block:$arguments, ->offset:4, ->type:"i32")
    $drag_x = raw::load(->block:$arguments, ->offset:8, ->type:"i32")
    $drag_y = raw::load(->block:$arguments, ->offset:12, ->type:"i32")
    $work_y = raw::load(->block:$arguments, ->offset:16, ->type:"i32")
    $work_height = raw::load(->block:$arguments, ->offset:20, ->type:"i32")
    $x = $mouse_x - $drag_x
    $y = $mouse_y - $drag_y
    if $y < $work_y :: {
        $y = $work_y
    }
    $bottom = $work_y + $work_height - 34
    if $y > $bottom :: {
        $y = $bottom
    }
    raw::store(->block:$window, ->offset:4, ->type:"i32", ->value:$x)
    raw::store(->block:$window, ->offset:8, ->type:"i32", ->value:$y)
}

@export("fabric_wm_resize")
@unsafe
def fos::wm_resize($window $[raw::Block], $arguments $[raw::Block]) :: {
    $origin_x = raw::load(->block:$arguments, ->offset:0, ->type:"i32")
    $origin_y = raw::load(->block:$arguments, ->offset:4, ->type:"i32")
    $origin_width = raw::load(->block:$arguments, ->offset:8, ->type:"i32")
    $origin_height = raw::load(->block:$arguments, ->offset:12, ->type:"i32")
    $delta_x = raw::load(->block:$arguments, ->offset:16, ->type:"i32")
    $delta_y = raw::load(->block:$arguments, ->offset:20, ->type:"i32")
    $zones = raw::load(->block:$arguments, ->offset:24, ->type:"i32")
    $minimum_width = raw::load(->block:$arguments, ->offset:28, ->type:"i32")
    $minimum_height = raw::load(->block:$arguments, ->offset:32, ->type:"i32")
    $x = $origin_x
    $y = $origin_y
    $width = $origin_width
    $height = $origin_height
    if $zones % 2 >= 1 :: {
        $width = $origin_width - $delta_x
        if $width < $minimum_width :: {
            $width = $minimum_width
        }
        $x = $origin_x + $origin_width - $width
    }
    if $zones % 4 >= 2 :: {
        $width = $origin_width + $delta_x
        if $width < $minimum_width :: {
            $width = $minimum_width
        }
    }
    if $zones % 8 >= 4 :: {
        $height = $origin_height - $delta_y
        if $height < $minimum_height :: {
            $height = $minimum_height
        }
        $y = $origin_y + $origin_height - $height
    }
    if $zones % 16 >= 8 :: {
        $height = $origin_height + $delta_y
        if $height < $minimum_height :: {
            $height = $minimum_height
        }
    }
    raw::store(->block:$window, ->offset:4, ->type:"i32", ->value:$x)
    raw::store(->block:$window, ->offset:8, ->type:"i32", ->value:$y)
    raw::store(->block:$window, ->offset:12, ->type:"i32", ->value:$width)
    raw::store(->block:$window, ->offset:16, ->type:"i32", ->value:$height)
}

@export("fabric_wm_find_app")
@unsafe
def fos::wm_find_app($windows $[raw::Block], $app $[number]) -> $[number] :: {
    $index = 0
    while $index < 12 :: {
        $offset = $index * 56
        $window_app = raw::load(->block:$windows, ->offset:$offset, ->type:"i32")
        $open_offset = $offset + 20
        $open = raw::load(->block:$windows, ->offset:$open_offset, ->type:"i32")
        if $open !~ 0 and $window_app == $app :: {
            return $index
        }
        $index += 1
    }
    return -1
}

@export("fabric_wm_resize_zone")
@unsafe
def fos::wm_resize_zone($window $[raw::Block], $x $[number], $y $[number]) -> $[number] :: {
    $maximized = raw::load(->block:$window, ->offset:28, ->type:"i32")
    if $maximized !~ 0 :: {
        return 0
    }
    $left = raw::load(->block:$window, ->offset:4, ->type:"i32")
    $top = raw::load(->block:$window, ->offset:8, ->type:"i32")
    $width = raw::load(->block:$window, ->offset:12, ->type:"i32")
    $height = raw::load(->block:$window, ->offset:16, ->type:"i32")
    $zone = 0
    if $x < $left + 6 :: {
        $zone += 1
    }
    if $x >= $left + $width - 6 :: {
        $zone += 2
    }
    if $y < $top + 6 :: {
        $zone += 4
    }
    if $y >= $top + $height - 6 :: {
        $zone += 8
    }
    return $zone
}

^ Window-stack and focus state. The desktop retains damage tracking and presentation.
@export("fabric_wm_z_remove")
@unsafe
def fos::wm_z_remove($order $[raw::Block], $count_ptr $[raw::Block], $index $[number]) :: {
    $count = raw::load(->block:$count_ptr, ->offset:0, ->type:"i32")
    $position = 0
    while $position < $count :: {
        if raw::load(->block:$order, ->offset:$position * 4, ->type:"i32") == $index :: {
            $next = $position
            while $next + 1 < $count :: {
                $value = raw::load(->block:$order, ->offset:($next + 1) * 4, ->type:"i32")
                raw::store(->block:$order, ->offset:$next * 4, ->type:"i32", ->value:$value)
                $next += 1
            }
            $count -= 1
            raw::store(->block:$count_ptr, ->offset:0, ->type:"i32", ->value:$count)
            return
        }
        $position += 1
    }
}

@export("fabric_wm_raise")
@unsafe
def fos::wm_raise($order $[raw::Block], $count_ptr $[raw::Block], $active_ptr $[raw::Block], $windows $[raw::Block], $index $[number]) :: {
    if $index < 0 or $index >= 12 :: {
        return
    }
    $window_offset = $index * 56
    if raw::load(->block:$windows, ->offset:$window_offset + 20, ->type:"i32") == 0 :: {
        return
    }
    fos::wm_z_remove($order, $count_ptr, $index)
    $count = raw::load(->block:$count_ptr, ->offset:0, ->type:"i32")
    if $count >= 12 :: {
        return
    }
    raw::store(->block:$order, ->offset:$count * 4, ->type:"i32", ->value:$index)
    raw::store(->block:$count_ptr, ->offset:0, ->type:"i32", ->value:$count + 1)
    raw::store(->block:$windows, ->offset:$window_offset + 24, ->type:"i32", ->value:0)
    raw::store(->block:$active_ptr, ->offset:0, ->type:"i32", ->value:$index)
}

@export("fabric_wm_deactivate_top")
@unsafe
def fos::wm_deactivate_top($order $[raw::Block], $count_ptr $[raw::Block], $active_ptr $[raw::Block], $windows $[raw::Block]) -> $[number] :: {
    $count = raw::load(->block:$count_ptr, ->offset:0, ->type:"i32")
    $active = -1
    $position = $count - 1
    while $position >= 0 :: {
        $index = raw::load(->block:$order, ->offset:$position * 4, ->type:"i32")
        if $index >= 0 and $index < 12 :: {
            $offset = $index * 56
            $open = raw::load(->block:$windows, ->offset:$offset + 20, ->type:"i32")
            $minimized = raw::load(->block:$windows, ->offset:$offset + 24, ->type:"i32")
            if $open !~ 0 and $minimized == 0 :: {
                $active = $index
                $position = -1
            }
        }
        $position -= 1
    }
    raw::store(->block:$active_ptr, ->offset:0, ->type:"i32", ->value:$active)
    return $active
}

@export("fabric_wm_focus_next")
@unsafe
def fos::wm_focus_next($order $[raw::Block], $count_ptr $[raw::Block], $windows $[raw::Block]) -> $[number] :: {
    $count = raw::load(->block:$count_ptr, ->offset:0, ->type:"i32")
    if $count < 2 :: {
        return -1
    }
    $position = 0
    while $position < $count :: {
        $index = raw::load(->block:$order, ->offset:$position * 4, ->type:"i32")
        if $index >= 0 and $index < 12 :: {
            $offset = $index * 56
            if raw::load(->block:$windows, ->offset:$offset + 20, ->type:"i32") !~ 0 :: {
                return $index
            }
        }
        $position += 1
    }
    return -1
}

@export("fabric_wm_close")
@unsafe
def fos::wm_close($window $[raw::Block]) :: {
    raw::store(->block:$window, ->offset:20, ->type:"i32", ->value:0)
}

@export("fabric_wm_minimize")
@unsafe
def fos::wm_minimize($window $[raw::Block]) :: {
    raw::store(->block:$window, ->offset:24, ->type:"i32", ->value:1)
}

@export("fabric_wm_toggle_maximize")
@unsafe
def fos::wm_toggle_maximize($window $[raw::Block], $work_area $[raw::Block]) :: {
    $maximized = raw::load(->block:$window, ->offset:28, ->type:"i32")
    if $maximized == 0 :: {
        $x = raw::load(->block:$window, ->offset:4, ->type:"i32")
        $y = raw::load(->block:$window, ->offset:8, ->type:"i32")
        $width = raw::load(->block:$window, ->offset:12, ->type:"i32")
        $height = raw::load(->block:$window, ->offset:16, ->type:"i32")
        raw::store(->block:$window, ->offset:32, ->type:"i32", ->value:$x)
        raw::store(->block:$window, ->offset:36, ->type:"i32", ->value:$y)
        raw::store(->block:$window, ->offset:40, ->type:"i32", ->value:$width)
        raw::store(->block:$window, ->offset:44, ->type:"i32", ->value:$height)
        raw::store(->block:$window, ->offset:4, ->type:"i32", ->value:raw::load(->block:$work_area, ->offset:0, ->type:"i32"))
        raw::store(->block:$window, ->offset:8, ->type:"i32", ->value:raw::load(->block:$work_area, ->offset:4, ->type:"i32"))
        raw::store(->block:$window, ->offset:12, ->type:"i32", ->value:raw::load(->block:$work_area, ->offset:8, ->type:"i32"))
        raw::store(->block:$window, ->offset:16, ->type:"i32", ->value:raw::load(->block:$work_area, ->offset:12, ->type:"i32"))
        raw::store(->block:$window, ->offset:28, ->type:"i32", ->value:1)
    } else :: {
        raw::store(->block:$window, ->offset:4, ->type:"i32", ->value:raw::load(->block:$window, ->offset:32, ->type:"i32"))
        raw::store(->block:$window, ->offset:8, ->type:"i32", ->value:raw::load(->block:$window, ->offset:36, ->type:"i32"))
        raw::store(->block:$window, ->offset:12, ->type:"i32", ->value:raw::load(->block:$window, ->offset:40, ->type:"i32"))
        raw::store(->block:$window, ->offset:16, ->type:"i32", ->value:raw::load(->block:$window, ->offset:44, ->type:"i32"))
        raw::store(->block:$window, ->offset:28, ->type:"i32", ->value:0)
    }
}

@export("fabric_wm_create_window")
@unsafe
def fos::wm_create_window($windows $[raw::Block], $work_area $[raw::Block], $app $[number], $default_width $[number], $default_height $[number], $opened $[number]) -> $[number] :: {
    $slot = -1
    $open_count = 0
    $index = 0
    while $index < 12 :: {
        $offset = $index * 56
        if raw::load(->block:$windows, ->offset:$offset + 20, ->type:"i32") == 0 :: {
            if $slot < 0 :: {
                $slot = $index
            }
        } else :: {
            $open_count += 1
        }
        $index += 1
    }
    if $slot < 0 :: {
        return -1
    }
    $area_x = raw::load(->block:$work_area, ->offset:0, ->type:"i32")
    $area_y = raw::load(->block:$work_area, ->offset:4, ->type:"i32")
    $area_width = raw::load(->block:$work_area, ->offset:8, ->type:"i32")
    $area_height = raw::load(->block:$work_area, ->offset:12, ->type:"i32")
    $width = $default_width
    $height = $default_height
    if $width > $area_width - 40 :: {
        $width = $area_width - 40
    }
    if $height > $area_height - 40 :: {
        $height = $area_height - 40
    }
    $x = $area_x + 90 + $open_count * 34
    $y = $area_y + 40 + $open_count * 30
    if $x + $width > $area_x + $area_width - 12 :: {
        $x = $area_x + 20
    }
    if $y + $height > $area_y + $area_height - 12 :: {
        $y = $area_y + 12
    }
    $offset = $slot * 56
    raw::store(->block:$windows, ->offset:$offset, ->type:"i32", ->value:$app)
    raw::store(->block:$windows, ->offset:$offset + 4, ->type:"i32", ->value:$x)
    raw::store(->block:$windows, ->offset:$offset + 8, ->type:"i32", ->value:$y)
    raw::store(->block:$windows, ->offset:$offset + 12, ->type:"i32", ->value:$width)
    raw::store(->block:$windows, ->offset:$offset + 16, ->type:"i32", ->value:$height)
    raw::store(->block:$windows, ->offset:$offset + 20, ->type:"i32", ->value:1)
    raw::store(->block:$windows, ->offset:$offset + 24, ->type:"i32", ->value:0)
    raw::store(->block:$windows, ->offset:$offset + 28, ->type:"i32", ->value:0)
    raw::store(->block:$windows, ->offset:$offset + 32, ->type:"i32", ->value:0)
    raw::store(->block:$windows, ->offset:$offset + 36, ->type:"i32", ->value:0)
    raw::store(->block:$windows, ->offset:$offset + 40, ->type:"i32", ->value:0)
    raw::store(->block:$windows, ->offset:$offset + 44, ->type:"i32", ->value:0)
    raw::store(->block:$windows, ->offset:$offset + 48, ->type:"u64", ->value:$opened)
    return $slot
}

@export("fabric_wm_window_at")
@unsafe
def fos::wm_window_at($order $[raw::Block], $count_ptr $[raw::Block], $windows $[raw::Block], $x $[number], $y $[number]) -> $[number] :: {
    $count = raw::load(->block:$count_ptr, ->offset:0, ->type:"i32")
    $position = $count - 1
    while $position >= 0 :: {
        $index = raw::load(->block:$order, ->offset:$position * 4, ->type:"i32")
        if $index >= 0 and $index < 12 :: {
            $offset = $index * 56
            $open = raw::load(->block:$windows, ->offset:$offset + 20, ->type:"i32")
            $minimized = raw::load(->block:$windows, ->offset:$offset + 24, ->type:"i32")
            if $open !~ 0 and $minimized == 0 :: {
                $left = raw::load(->block:$windows, ->offset:$offset + 4, ->type:"i32")
                $top = raw::load(->block:$windows, ->offset:$offset + 8, ->type:"i32")
                $width = raw::load(->block:$windows, ->offset:$offset + 12, ->type:"i32")
                $height = raw::load(->block:$windows, ->offset:$offset + 16, ->type:"i32")
                if raw::load(->block:$windows, ->offset:$offset + 28, ->type:"i32") == 0 :: {
                    $left -= 4
                    $top -= 4
                    $width += 8
                    $height += 8
                }
                if $x >= $left and $y >= $top and $x < $left + $width and $y < $top + $height :: {
                    return $index
                }
            }
        }
        $position -= 1
    }
    return -1
}


^ PS/2 input decoding shared with the FOS desktop.

@export("fabric_scancode_to_key")
@unsafe
def fos::scancode_to_key($code $[number], $shift $[number], $caps_lock $[number]) -> $[number] :: {
    if $code >= 58 :: {
        return 0
    }
    $normal $[raw::Block] >> raw::static(->text:"\u{0}\u{1b}1234567890-=\u{8}\tqwertyuiop[]\n\u{0}asdfghjkl;'`\u{0}\\zxcvbnm,./\u{0}*\u{0} ")
    $shifted $[raw::Block] >> raw::static(->text:"\u{0}\u{1b}!@#$%^&*()_+\u{8}\tQWERTYUIOP{}\n\u{0}ASDFGHJKL:\"~\u{0}|ZXCVBNM<>?\u{0}*\u{0} ")
    $character = raw::load(->block:$normal, ->offset:$code, ->type:"u8")
    if $shift !~ 0 :: {
        $character = raw::load(->block:$shifted, ->offset:$code, ->type:"u8")
    }
    if $caps_lock !~ 0 and $character >= 97 and $character <= 122 :: {
        $character -= 32
    } else if $caps_lock !~ 0 and $shift !~ 0 and $character >= 65 and $character <= 90 :: {
        $character += 32
    }
    return $character
}

@export("fabric_mouse_packet_step")
@unsafe
def fos::mouse_packet_step($state $[raw::Block], $value $[number]) -> $[number] :: {
    $index = raw::load(->block:$state, ->offset:0, ->type:"i32")
    $byte = $value % 256
    if $index == 0 :: {
        if $byte % 16 < 8 :: {
            return 0
        }
        raw::store(->block:$state, ->offset:4, ->type:"u8", ->value:$byte)
        raw::store(->block:$state, ->offset:0, ->type:"i32", ->value:1)
        return 0
    }
    if $index == 1 :: {
        raw::store(->block:$state, ->offset:5, ->type:"u8", ->value:$byte)
        raw::store(->block:$state, ->offset:0, ->type:"i32", ->value:2)
        return 0
    }
    raw::store(->block:$state, ->offset:6, ->type:"u8", ->value:$byte)
    raw::store(->block:$state, ->offset:0, ->type:"i32", ->value:0)
    $flags = raw::load(->block:$state, ->offset:4, ->type:"u8")
    if $flags >= 64 :: {
        return 0
    }
    $dx = raw::load(->block:$state, ->offset:5, ->type:"i8")
    $dy = 0 - raw::load(->block:$state, ->offset:6, ->type:"i8")
    $buttons = $flags % 8
    $packed_x = ($dx + 256) % 256
    $packed_y = (($dy + 256) % 256) * 256
    return 2147483648 + $packed_y + $packed_x + $buttons * 65536
}

^ Widget registry operations. Widget records are owner, id, x, y, width, height (24 bytes).
@export("fabric_ui_begin")
@unsafe
def fos::ui_begin($widgets $[raw::Block], $count_ptr $[raw::Block], $owner $[number]) :: {
    $count = raw::load(->block:$count_ptr, ->offset:0, ->type:"i32")
    $read = 0
    $write = 0
    while $read < $count :: {
        $offset = $read * 24
        $record_owner = raw::load(->block:$widgets, ->offset:$offset, ->type:"i32")
        if $record_owner !~ $owner :: {
            if $write !~ $read :: {
                raw::copy(->from:$widgets, ->from_offset:$offset, ->to:$widgets, ->to_offset:$write * 24, ->length:24)
            }
            $write += 1
        }
        $read += 1
    }
    raw::store(->block:$count_ptr, ->offset:0, ->type:"i32", ->value:$write)
}

@export("fabric_ui_widget")
@unsafe
def fos::ui_widget($widgets $[raw::Block], $count_ptr $[raw::Block], $rect $[raw::Block], $arguments $[raw::Block]) -> $[number] :: {
    $owner = raw::load(->block:$arguments, ->offset:0, ->type:"i32")
    $id = raw::load(->block:$arguments, ->offset:4, ->type:"i32")
    $hover_owner = raw::load(->block:$arguments, ->offset:8, ->type:"i32")
    $hover_id = raw::load(->block:$arguments, ->offset:12, ->type:"i32")
    $count = raw::load(->block:$count_ptr, ->offset:0, ->type:"i32")
    if $count < 384 :: {
        $offset = $count * 24
        raw::store(->block:$widgets, ->offset:$offset, ->type:"i32", ->value:$owner)
        raw::store(->block:$widgets, ->offset:$offset + 4, ->type:"i32", ->value:$id)
        raw::copy(->from:$rect, ->from_offset:0, ->to:$widgets, ->to_offset:$offset + 8, ->length:16)
        raw::store(->block:$count_ptr, ->offset:0, ->type:"i32", ->value:$count + 1)
    }
    if $hover_owner == $owner and $hover_id == $id :: {
        return 1
    }
    return 0
}

@export("fabric_ui_hovered")
def fos::ui_hovered($owner $[number], $id $[number], $hover_owner $[number], $hover_id $[number]) -> $[number] :: {
    if $hover_owner == $owner and $hover_id == $id :: {
        return 1
    }
    return 0
}

@export("fabric_ui_find_widget")
@unsafe
def fos::ui_find_widget($widgets $[raw::Block], $count_ptr $[raw::Block], $owner $[number], $x $[number], $y $[number], $output $[raw::Block]) -> $[number] :: {
    $count = raw::load(->block:$count_ptr, ->offset:0, ->type:"i32")
    $index = $count - 1
    while $index >= 0 :: {
        $offset = $index * 24
        if raw::load(->block:$widgets, ->offset:$offset, ->type:"i32") == $owner :: {
            $left = raw::load(->block:$widgets, ->offset:$offset + 8, ->type:"i32")
            $top = raw::load(->block:$widgets, ->offset:$offset + 12, ->type:"i32")
            $width = raw::load(->block:$widgets, ->offset:$offset + 16, ->type:"i32")
            $height = raw::load(->block:$widgets, ->offset:$offset + 20, ->type:"i32")
            if $width > 0 and $height > 0 and $x >= $left and $y >= $top and $x < $left + $width and $y < $top + $height :: {
                raw::copy(->from:$widgets, ->from_offset:$offset, ->to:$output, ->to_offset:0, ->length:24)
                return 1
            }
        }
        $index -= 1
    }
    return 0
}


^ FOS application behavior shared with the C graphics and hardware adapters.

@export("fabric_app_terminal_print")
@unsafe
def fos::app_terminal_print($lines $[raw::Block], $colors $[raw::Block], $count_ptr $[raw::Block], $scroll_ptr $[raw::Block], $color $[number], $text $[raw::Block]) :: {
    $count = raw::load(->block:$count_ptr, ->offset:0, ->type:"i32")
    $source_offset = 0
    $done = 0
    while $done == 0 :: {
        $length = 0
        while raw::load(->block:$text, ->offset:$source_offset + $length, ->type:"u8") !~ 0 and raw::load(->block:$text, ->offset:$source_offset + $length, ->type:"u8") !~ 10 :: {
            $length += 1
        }
        if $count == 300 :: {
            raw::copy(->from:$lines, ->from_offset:120, ->to:$lines, ->to_offset:0, ->length:35880)
            raw::copy(->from:$colors, ->from_offset:1, ->to:$colors, ->to_offset:0, ->length:299)
            $count -= 1
        }
        $copy_length = $length
        if $copy_length > 119 :: {
            $copy_length = 119
        }
        $index = 0
        while $index < $copy_length :: {
            $byte = raw::load(->block:$text, ->offset:$source_offset + $index, ->type:"u8")
            raw::store(->block:$lines, ->offset:$count * 120 + $index, ->type:"u8", ->value:$byte)
            $index += 1
        }
        raw::store(->block:$lines, ->offset:$count * 120 + $copy_length, ->type:"u8", ->value:0)
        raw::store(->block:$colors, ->offset:$count, ->type:"u8", ->value:$color)
        $count += 1
        if raw::load(->block:$text, ->offset:$source_offset + $length, ->type:"u8") == 0 :: {
            $done = 1
        } else :: {
            $source_offset += $length + 1
        }
    }
    raw::store(->block:$count_ptr, ->offset:0, ->type:"i32", ->value:$count)
    raw::store(->block:$scroll_ptr, ->offset:0, ->type:"i32", ->value:0)
}

@export("fabric_app_terminal_key")
@unsafe
def fos::app_terminal_key($input $[raw::Block], $history $[raw::Block], $state $[raw::Block], $terminal_lines_ptr $[raw::Block]) -> $[number] :: {
    $key = raw::load(->block:$state, ->offset:20, ->type:"i32")
    $control = raw::load(->block:$state, ->offset:24, ->type:"i32")
    $length = raw::load(->block:$state, ->offset:0, ->type:"i32")
    $position = raw::load(->block:$state, ->offset:4, ->type:"i32")
    $history_count = raw::load(->block:$state, ->offset:8, ->type:"i32")
    $history_index = raw::load(->block:$state, ->offset:12, ->type:"i32")
    $scroll = raw::load(->block:$state, ->offset:16, ->type:"i32")
    $lines = raw::load(->block:$terminal_lines_ptr, ->offset:0, ->type:"i32")

    if $control !~ 0 and ($key == 108 or $key == 76) :: {
        return 2
    }
    if $control !~ 0 and ($key == 99 or $key == 67) :: {
        raw::store(->block:$state, ->offset:0, ->type:"i32", ->value:0)
        raw::store(->block:$state, ->offset:4, ->type:"i32", ->value:0)
        raw::store(->block:$input, ->offset:0, ->type:"u8", ->value:0)
        raw::store(->block:$state, ->offset:16, ->type:"i32", ->value:0)
        return 3
    }

    if $key == 10 :: {
        if $length > 0 :: {
            if $history_count < 10 :: {
                $history_count += 1
            }
            $index = $history_count - 1
            while $index > 0 :: {
                raw::copy(->from:$history, ->from_offset:($index - 1) * 96, ->to:$history, ->to_offset:$index * 96, ->length:96)
                $index -= 1
            }
            raw::copy(->from:$input, ->from_offset:0, ->to:$history, ->to_offset:0, ->length:96)
        }
        raw::store(->block:$state, ->offset:8, ->type:"i32", ->value:$history_count)
        raw::store(->block:$state, ->offset:12, ->type:"i32", ->value:-1)
        raw::store(->block:$state, ->offset:0, ->type:"i32", ->value:0)
        raw::store(->block:$state, ->offset:4, ->type:"i32", ->value:0)
        raw::store(->block:$input, ->offset:0, ->type:"u8", ->value:0)
        raw::store(->block:$state, ->offset:16, ->type:"i32", ->value:0)
        return 1
    } else if $key == 8 :: {
        if $position > 0 :: {
            $index = $position - 1
            while $index < $length :: {
                $byte = raw::load(->block:$input, ->offset:$index + 1, ->type:"u8")
                raw::store(->block:$input, ->offset:$index, ->type:"u8", ->value:$byte)
                $index += 1
            }
            $position -= 1
            $length -= 1
        }
    } else if $key == 262 :: {
        if $position < $length :: {
            $index = $position
            while $index < $length :: {
                $byte = raw::load(->block:$input, ->offset:$index + 1, ->type:"u8")
                raw::store(->block:$input, ->offset:$index, ->type:"u8", ->value:$byte)
                $index += 1
            }
            $length -= 1
        }
    } else if $key == 258 :: {
        if $position > 0 :: {
            $position -= 1
        }
    } else if $key == 259 :: {
        if $position < $length :: {
            $position += 1
        }
    } else if $key == 260 :: {
        $position = 0
    } else if $key == 261 :: {
        $position = $length
    } else if $key == 256 or $key == 257 :: {
        if $key == 256 and $history_index + 1 < $history_count :: {
            $history_index += 1
        } else if $key == 257 and $history_index >= 0 :: {
            $history_index -= 1
        }
        if $history_index >= 0 :: {
            raw::copy(->from:$history, ->from_offset:$history_index * 96, ->to:$input, ->to_offset:0, ->length:96)
            $length = 0
            while $length < 95 and raw::load(->block:$input, ->offset:$length, ->type:"u8") !~ 0 :: {
                $length += 1
            }
            $position = $length
        } else :: {
            raw::store(->block:$input, ->offset:0, ->type:"u8", ->value:0)
            $length = 0
            $position = 0
        }
    } else if $key == 263 :: {
        $scroll += 5
        if $scroll > $lines :: {
            $scroll = $lines
        }
    } else if $key == 264 :: {
        $scroll -= 5
        if $scroll < 0 :: {
            $scroll = 0
        }
    } else if $key >= 32 and $key < 127 and $length < 90 :: {
        $index = $length
        while $index >= $position :: {
            $byte = raw::load(->block:$input, ->offset:$index, ->type:"u8")
            raw::store(->block:$input, ->offset:$index + 1, ->type:"u8", ->value:$byte)
            $index -= 1
        }
        raw::store(->block:$input, ->offset:$position, ->type:"u8", ->value:$key)
        $position += 1
        $length += 1
    }

    if $key !~ 263 and $key !~ 264 :: {
        $scroll = 0
    }
    raw::store(->block:$state, ->offset:0, ->type:"i32", ->value:$length)
    raw::store(->block:$state, ->offset:4, ->type:"i32", ->value:$position)
    raw::store(->block:$state, ->offset:12, ->type:"i32", ->value:$history_index)
    raw::store(->block:$state, ->offset:16, ->type:"i32", ->value:$scroll)
    return 0
}

@export("fabric_app_files_widget")
@unsafe
def fos::app_files_widget($selection_ptr $[raw::Block], $id $[number]) :: {
    if $id >= 200 :: {
        raw::store(->block:$selection_ptr, ->offset:0, ->type:"i32", ->value:$id - 200)
    }
}

@export("fabric_app_files_key")
@unsafe
def fos::app_files_key($selection_ptr $[raw::Block], $key $[number], $module_count $[number]) :: {
    $selection = raw::load(->block:$selection_ptr, ->offset:0, ->type:"i32")
    if $key == 256 and $selection > 0 :: {
        $selection -= 1
    }
    if $key == 257 and $selection + 1 < $module_count :: {
        $selection += 1
    }
    raw::store(->block:$selection_ptr, ->offset:0, ->type:"i32", ->value:$selection)
}

@export("fabric_app_settings_key")
@unsafe
def fos::app_settings_key($scroll_ptr $[raw::Block], $key $[number]) :: {
    $scroll = raw::load(->block:$scroll_ptr, ->offset:0, ->type:"i32")
    if $key == 257 or $key == 263 :: {
        $scroll += 40
    }
    if $key == 256 or $key == 264 :: {
        $scroll -= 40
    }
    if $scroll < 0 :: {
        $scroll = 0
    }
    if $scroll > 260 :: {
        $scroll = 260
    }
    raw::store(->block:$scroll_ptr, ->offset:0, ->type:"i32", ->value:$scroll)
}

@export("fabric_app_term_split")
@unsafe
def fos::app_term_split($command $[raw::Block]) -> $[number] :: {
    $index = 0
    while raw::load(->block:$command, ->offset:$index, ->type:"u8") !~ 0 :: {
        if raw::load(->block:$command, ->offset:$index, ->type:"u8") == 32 :: {
            raw::store(->block:$command, ->offset:$index, ->type:"u8", ->value:0)
            $index += 1
            while raw::load(->block:$command, ->offset:$index, ->type:"u8") == 32 :: {
                $index += 1
            }
            return $index
        }
        $index += 1
    }
    return $index
}

@export("fabric_app_term_command")
@unsafe
def fos::app_term_command($command $[raw::Block]) -> $[number] :: {
    $candidate $[raw::Block] >> raw::static(->text:"help\u{0}")
    if fos::strcmp($command, $candidate) == 0 :: {
        return 1
    }
    $candidate $[raw::Block] >> raw::static(->text:"clear\u{0}")
    if fos::strcmp($command, $candidate) == 0 :: {
        return 2
    }
    $candidate $[raw::Block] >> raw::static(->text:"echo\u{0}")
    if fos::strcmp($command, $candidate) == 0 :: {
        return 3
    }
    $candidate $[raw::Block] >> raw::static(->text:"uname\u{0}")
    if fos::strcmp($command, $candidate) == 0 :: {
        return 4
    }
    $candidate $[raw::Block] >> raw::static(->text:"info\u{0}")
    if fos::strcmp($command, $candidate) == 0 :: {
        return 5
    }
    $candidate $[raw::Block] >> raw::static(->text:"uptime\u{0}")
    if fos::strcmp($command, $candidate) == 0 :: {
        return 6
    }
    $candidate $[raw::Block] >> raw::static(->text:"date\u{0}")
    if fos::strcmp($command, $candidate) == 0 :: {
        return 7
    }
    $candidate $[raw::Block] >> raw::static(->text:"cpu\u{0}")
    if fos::strcmp($command, $candidate) == 0 :: {
        return 8
    }
    $candidate $[raw::Block] >> raw::static(->text:"mem\u{0}")
    if fos::strcmp($command, $candidate) == 0 :: {
        return 9
    }
    $candidate $[raw::Block] >> raw::static(->text:"ls\u{0}")
    if fos::strcmp($command, $candidate) == 0 :: {
        return 10
    }
    $candidate $[raw::Block] >> raw::static(->text:"theme\u{0}")
    if fos::strcmp($command, $candidate) == 0 :: {
        return 11
    }
    $candidate $[raw::Block] >> raw::static(->text:"accent\u{0}")
    if fos::strcmp($command, $candidate) == 0 :: {
        return 12
    }
    $candidate $[raw::Block] >> raw::static(->text:"wallpaper\u{0}")
    if fos::strcmp($command, $candidate) == 0 :: {
        return 13
    }
    $candidate $[raw::Block] >> raw::static(->text:"open\u{0}")
    if fos::strcmp($command, $candidate) == 0 :: {
        return 14
    }
    $candidate $[raw::Block] >> raw::static(->text:"reboot\u{0}")
    if fos::strcmp($command, $candidate) == 0 :: {
        return 15
    }
    $candidate $[raw::Block] >> raw::static(->text:"poweroff\u{0}")
    if fos::strcmp($command, $candidate) == 0 :: {
        return 16
    }
    $candidate $[raw::Block] >> raw::static(->text:"panic\u{0}")
    if fos::strcmp($command, $candidate) == 0 :: {
        return 17
    }
    return 0
}

@export("fabric_app_lookup")
@unsafe
def fos::app_lookup($name $[raw::Block]) -> $[number] :: {
    $candidate $[raw::Block] >> raw::static(->text:"terminal\u{0}")
    if fos::strcmp($name, $candidate) == 0 :: {
        return 0
    }
    $candidate $[raw::Block] >> raw::static(->text:"files\u{0}")
    if fos::strcmp($name, $candidate) == 0 :: {
        return 1
    }
    $candidate $[raw::Block] >> raw::static(->text:"monitor\u{0}")
    if fos::strcmp($name, $candidate) == 0 :: {
        return 2
    }
    $candidate $[raw::Block] >> raw::static(->text:"tasks\u{0}")
    if fos::strcmp($name, $candidate) == 0 :: {
        return 3
    }
    $candidate $[raw::Block] >> raw::static(->text:"settings\u{0}")
    if fos::strcmp($name, $candidate) == 0 :: {
        return 4
    }
    $candidate $[raw::Block] >> raw::static(->text:"about\u{0}")
    if fos::strcmp($name, $candidate) == 0 :: {
        return 5
    }
    return -1
}

@export("fabric_app_theme_value")
@unsafe
def fos::app_theme_value($name $[raw::Block]) -> $[number] :: {
    $candidate $[raw::Block] >> raw::static(->text:"light\u{0}")
    if fos::strcmp($name, $candidate) == 0 :: {
        return 0
    }
    $candidate $[raw::Block] >> raw::static(->text:"dark\u{0}")
    if fos::strcmp($name, $candidate) == 0 :: {
        return 1
    }
    return -1
}

@export("fabric_app_accent_index")
@unsafe
def fos::app_accent_index($name $[raw::Block]) -> $[number] :: {
    $candidate $[raw::Block] >> raw::static(->text:"blue\u{0}")
    if fos::strcmp($name, $candidate) == 0 :: {
        return 0
    }
    $candidate $[raw::Block] >> raw::static(->text:"teal\u{0}")
    if fos::strcmp($name, $candidate) == 0 :: {
        return 1
    }
    $candidate $[raw::Block] >> raw::static(->text:"green\u{0}")
    if fos::strcmp($name, $candidate) == 0 :: {
        return 2
    }
    $candidate $[raw::Block] >> raw::static(->text:"orange\u{0}")
    if fos::strcmp($name, $candidate) == 0 :: {
        return 3
    }
    $candidate $[raw::Block] >> raw::static(->text:"red\u{0}")
    if fos::strcmp($name, $candidate) == 0 :: {
        return 4
    }
    $candidate $[raw::Block] >> raw::static(->text:"purple\u{0}")
    if fos::strcmp($name, $candidate) == 0 :: {
        return 5
    }
    return -1
}

@export("fabric_app_settings_action")
@unsafe
def fos::app_settings_action($panel_position $[raw::Block], $panel_size $[raw::Block], $clock_format $[raw::Block], $date_visibility $[raw::Block], $id $[number]) -> $[number] :: {
    if $id == 100 :: {
        return 1
    }
    if $id == 101 :: {
        return 2
    }
    if $id >= 110 and $id < 116 :: {
        return 100 + $id - 110
    }
    if $id >= 120 and $id < 124 :: {
        return 200 + $id - 120
    }
    if $id == 130 or $id == 131 :: {
        $flag = 0
        if $id == 130 :: {
            $flag = 1
        }
        raw::store(->block:$panel_position, ->offset:0, ->type:"i32", ->value:$flag)
        return 3
    }
    if $id >= 140 and $id <= 142 :: {
        raw::store(->block:$panel_size, ->offset:0, ->type:"i32", ->value:$id - 140)
        return 3
    }
    if $id == 150 or $id == 151 :: {
        $flag = 0
        if $id == 150 :: {
            $flag = 1
        }
        raw::store(->block:$clock_format, ->offset:0, ->type:"i32", ->value:$flag)
        return 4
    }
    if $id == 160 or $id == 161 :: {
        $flag = 0
        if $id == 160 :: {
            $flag = 1
        }
        raw::store(->block:$date_visibility, ->offset:0, ->type:"i32", ->value:$flag)
        return 4
    }
    return 0
}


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


^ Payload entry and the platform calls, made through the FosApi function pointer table.

$g_api = 0

@indirect
@abi("->u64")
def call::long($target $[number]) -> $[number] :: {
    return 0
}

@indirect
@abi("->i32")
def call::int($target $[number]) -> $[number] :: {
    return 0
}

@indirect
def call::none($target $[number]) :: {
}

@indirect
@abi("ptr->")
def call::fill($target $[number], $dest $[number]) :: {
}

@indirect
@abi("ptr,ptr->")
def call::outs($target $[number], $first $[number], $second $[number]) :: {
}

@indirect
@abi("i32->ptr")
def call::at($target $[number], $index $[number]) -> $[number] :: {
    return 0
}

@indirect
@abi("ptr->ptr")
def call::find($target $[number], $name $[number]) -> $[number] :: {
    return 0
}

@indirect
@abi("ptr,i32,i32,i32,i32,i32->")
def call::blit($target $[number], $source $[number], $stride $[number], $x $[number], $y $[number], $w $[number], $h $[number]) :: {
}

def os::ms() -> $[number] :: {
    return call::long(mem::u64($g_api + 8))
}

def os::ticks() -> $[number] :: {
    return call::long(mem::u64($g_api + 16))
}

def os::key() -> $[number] :: {
    return call::int(mem::u64($g_api + 24))
}

def os::mouse() -> $[number] :: {
    return call::int(mem::u64($g_api + 32))
}

def os::idle() :: {
    call::none(mem::u64($g_api + 40))
}

def os::rtc($dest $[number]) :: {
    call::fill(mem::u64($g_api + 48), $dest)
}

def os::reboot() :: {
    call::none(mem::u64($g_api + 56))
}

def os::poweroff() :: {
    call::none(mem::u64($g_api + 64))
}

def os::crash() :: {
    call::none(mem::u64($g_api + 72))
}

def os::module_count() -> $[number] :: {
    return call::int(mem::u64($g_api + 80))
}

def os::module_at($index $[number]) -> $[number] :: {
    return call::at(mem::u64($g_api + 88), $index)
}

def os::module_find($name $[number]) -> $[number] :: {
    return call::find(mem::u64($g_api + 96), $name)
}

def os::sysinfo($dest $[number]) :: {
    call::fill(mem::u64($g_api + 104), $dest)
}

def os::display_size($width $[number], $height $[number]) :: {
    call::outs(mem::u64($g_api + 112), $width, $height)
}

def os::blit($source $[number], $stride $[number], $x $[number], $y $[number], $w $[number], $h $[number]) :: {
    call::blit(mem::u64($g_api + 120), $source, $stride, $x, $y, $w, $h)
}

@panic_handler
def os::panic($code $[number], $function $[number], $counter $[number]) :: {
    if $g_api !~ 0 :: {
        os::crash()
    }
}

@export("payload_entry")
@abi("ptr->")
def os::entry($api $[number]) :: {
    $g_api = $api
    if mem::u32($api) !~ 1 :: {
        return
    }
    heap::init(mem::u64($api + 128), mem::u64($api + 136))
    desk::main()
}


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


^ The six FOS applications: terminal, files, system monitor, task manager, settings and about.

$app_tl = 0
$app_tl_col = 0
$app_tl_n = 0
$app_input = 0
$app_hist = 0
$app_state = 0
$app_command = 0
$app_out = 0
$app_line = 0
$app_label = 0
$app_a = 0
$app_b = 0
$app_pre = 0
$app_si = 0
$app_time = 0
$app_term_ready = false
$app_files_sel = 0
$app_preview_idx = 0
$app_preview_img = 0
$app_preview_font = 0
$app_scaled = 0
$app_scaled_for = 0
$app_scaled_w = 0
$app_settings_scroll = 0
$app_thumbs = 0

def app::init() :: {
    $app_tl = mem::new(36000)
    $app_tl_col = mem::new(300)
    $app_tl_n = mem::new(4)
    $app_input = mem::new(96)
    $app_hist = mem::new(960)
    $app_state = mem::new(28)
    mem::puti($app_state + 12, -1)
    $app_command = mem::new(96)
    $app_out = mem::new(128)
    $app_line = mem::new(128)
    $app_label = mem::new(96)
    $app_a = mem::new(32)
    $app_b = mem::new(32)
    $app_pre = mem::new(96)
    $app_si = mem::new(128)
    $app_time = mem::new(24)
    $app_files_sel = mem::new(4)
    $app_preview_idx = -1
    $app_settings_scroll = mem::new(4)
    $app_thumbs = mem::new(64)
}

def app::version() -> $[number] :: {
    return cs::z(raw::static(->text:"0.6.0-dev\u{0}"))
}

def app::name($app $[number]) -> $[number] :: {
    if $app ~ 0 :: {
        return cs::z(raw::static(->text:"Terminal\u{0}"))
    }
    if $app ~ 1 :: {
        return cs::z(raw::static(->text:"Files\u{0}"))
    }
    if $app ~ 2 :: {
        return cs::z(raw::static(->text:"System Monitor\u{0}"))
    }
    if $app ~ 3 :: {
        return cs::z(raw::static(->text:"Task Manager\u{0}"))
    }
    if $app ~ 4 :: {
        return cs::z(raw::static(->text:"System Settings\u{0}"))
    }
    return cs::z(raw::static(->text:"About FOS\u{0}"))
}

def app::icon($app $[number]) -> $[number] :: {
    if $app ~ 0 :: {
        return cs::z(raw::static(->text:"terminal\u{0}"))
    }
    if $app ~ 1 :: {
        return cs::z(raw::static(->text:"files\u{0}"))
    }
    if $app ~ 2 or $app ~ 3 :: {
        return cs::z(raw::static(->text:"monitor\u{0}"))
    }
    if $app ~ 4 :: {
        return cs::z(raw::static(->text:"settings\u{0}"))
    }
    return cs::z(raw::static(->text:"about\u{0}"))
}

def app::desc($app $[number]) -> $[number] :: {
    if $app ~ 0 :: {
        return cs::z(raw::static(->text:"Command line for FOS\u{0}"))
    }
    if $app ~ 1 :: {
        return cs::z(raw::static(->text:"Browse loaded boot assets\u{0}"))
    }
    if $app ~ 2 :: {
        return cs::z(raw::static(->text:"CPU, memory and display status\u{0}"))
    }
    if $app ~ 3 :: {
        return cs::z(raw::static(->text:"Manage running applications\u{0}"))
    }
    if $app ~ 4 :: {
        return cs::z(raw::static(->text:"Theme, wallpaper, panel and clock\u{0}"))
    }
    return cs::z(raw::static(->text:"Version and system information\u{0}"))
}

def app::min_w($app $[number]) -> $[number] :: {
    if $app ~ 0 or $app ~ 3 :: {
        return 380
    }
    if $app ~ 1 :: {
        return 460
    }
    if $app ~ 2 :: {
        return 420
    }
    if $app ~ 4 :: {
        return 520
    }
    return 440
}

def app::min_h($app $[number]) -> $[number] :: {
    if $app ~ 0 :: {
        return 220
    }
    if $app ~ 1 :: {
        return 280
    }
    if $app ~ 2 :: {
        return 360
    }
    if $app ~ 3 :: {
        return 240
    }
    if $app ~ 4 :: {
        return 300
    }
    return 440
}

def app::def_w($app $[number]) -> $[number] :: {
    if $app ~ 0 :: {
        return 680
    }
    if $app ~ 1 :: {
        return 720
    }
    if $app ~ 2 or $app ~ 4 :: {
        return 640
    }
    if $app ~ 3 :: {
        return 520
    }
    return 480
}

def app::def_h($app $[number]) -> $[number] :: {
    if $app ~ 0 :: {
        return 420
    }
    if $app ~ 1 :: {
        return 460
    }
    if $app ~ 2 :: {
        return 520
    }
    if $app ~ 3 :: {
        return 380
    }
    if $app ~ 4 :: {
        return 540
    }
    return 500
}

def app::draw($app $[number], $c $[number]) :: {
    if $app ~ 0 :: {
        app::term_draw($c)
    } else if $app ~ 1 :: {
        app::files_draw($c)
    } else if $app ~ 2 :: {
        app::monitor_draw($c)
    } else if $app ~ 3 :: {
        app::tasks_draw($c)
    } else if $app ~ 4 :: {
        app::settings_draw($c)
    } else :: {
        app::about_draw($c)
    }
}

def app::has_widget($app $[number]) -> $[bool] :: {
    return $app ~ 1 or $app ~ 3 or $app ~ 4
}

def app::widget($app $[number], $id $[number]) :: {
    if $app ~ 1 :: {
        app::files_widget($id)
    } else if $app ~ 3 :: {
        app::tasks_widget($id)
    } else if $app ~ 4 :: {
        app::settings_widget($id)
    }
}

def app::has_key($app $[number]) -> $[bool] :: {
    return $app ~ 0 or $app ~ 1 or $app ~ 4
}

def app::key($app $[number], $key $[number]) :: {
    if $app ~ 0 :: {
        app::term_key($key)
    } else if $app ~ 1 :: {
        app::files_key($key)
    } else if $app ~ 4 :: {
        app::settings_key($key)
    }
}

@unsafe
def app::tprint($color $[number], $value $[number]) :: {
    $lines $[raw::Block] >> raw::map(->address:$app_tl, ->length:36000)
    $colors $[raw::Block] >> raw::map(->address:$app_tl_col, ->length:300)
    $count $[raw::Block] >> raw::map(->address:$app_tl_n, ->length:4)
    $scroll $[raw::Block] >> raw::map(->address:$app_state + 16, ->length:4)
    $text $[raw::Block] >> raw::map(->address:$value, ->length:cs::len($value) + 1)
    fos::app_terminal_print($lines, $colors, $count, $scroll, $color, $text)
}

def app::say($color $[number]) :: {
    app::tprint($color, $app_out)
}

def app::begin() :: {
    txt::begin($app_out, 110)
}

def app::term_boot() :: {
    if $app_term_ready :: {
        return
    }
    $app_term_ready = true
    app::begin()
    txt::add(raw::static(->text:"FOS "))
    txt::str(app::version())
    txt::add(raw::static(->text:" - Fabric Operating System"))
    app::say(1)
    app::tprint(2, cs::z(raw::static(->text:"Type 'help' for a list of commands.\u{0}")))
    app::tprint(0, cs::z(raw::static(->text:"\u{0}")))
}

def app::term_color($c $[number]) -> $[number] :: {
    if $c ~ 1 :: {
        return $d_accent
    }
    if $c ~ 2 :: {
        return col::rgb(150, 158, 165)
    }
    if $c ~ 3 :: {
        return col::rgb(237, 100, 112)
    }
    if $c ~ 4 :: {
        return col::rgb(98, 220, 150)
    }
    return th::term_fg()
}

def app::cmd_help() :: {
    app::tprint(0, cs::z(raw::static(->text:"help clear echo uname info uptime date cpu mem ls theme accent\u{0}")))
    app::tprint(0, cs::z(raw::static(->text:"wallpaper open reboot poweroff panic\u{0}")))
    app::tprint(2, cs::z(raw::static(->text:"theme light|dark   accent blue|teal|green|orange|red|purple\u{0}")))
    app::tprint(2, cs::z(raw::static(->text:"open terminal|files|monitor|tasks|settings|about\u{0}")))
}

def app::brand($fallback $[number]) -> $[number] :: {
    if mem::u8($app_si + 13) !~ 0 :: {
        return $app_si + 13
    }
    return $fallback
}

def app::cmd_info() :: {
    app::begin()
    txt::add(raw::static(->text:"FOS "))
    txt::str(app::version())
    txt::add(raw::static(->text:" on "))
    txt::str(app::brand(cs::z(raw::static(->text:"unknown CPU\u{0}"))))
    app::say(1)
    app::begin()
    txt::add(raw::static(->text:"Memory   "))
    txt::kib(mem::u64($app_si + 72))
    txt::add(raw::static(->text:" usable"))
    app::say(0)
    app::begin()
    txt::add(raw::static(->text:"Display  "))
    txt::int(mem::i32($app_si + 96))
    txt::add(raw::static(->text:"x"))
    txt::int(mem::i32($app_si + 100))
    txt::add(raw::static(->text:" "))
    txt::int(mem::i32($app_si + 108))
    txt::add(raw::static(->text:"bpp"))
    if mem::i32($app_si + 112) !~ 0 :: {
        txt::add(raw::static(->text:" write-combining"))
    }
    app::say(0)
    app::begin()
    txt::add(raw::static(->text:"Assets   "))
    txt::int(os::module_count())
    txt::add(raw::static(->text:" boot modules"))
    app::say(0)
}

def app::seconds_up() -> $[number] :: {
    return num::div(os::ms() - $d_boot_ms, 1000)
}

def app::cmd_uptime() :: {
    $seconds = app::seconds_up()
    app::begin()
    txt::add(raw::static(->text:"up "))
    txt::int(num::div($seconds, 60))
    txt::add(raw::static(->text:" min "))
    txt::int($seconds % 60)
    txt::add(raw::static(->text:" s"))
    app::say(0)
}

def app::cmd_date() :: {
    os::rtc($app_time)
    app::begin()
    txt::pad(mem::i32($app_time + 20), 4, 48)
    txt::char(45)
    txt::pad(mem::i32($app_time + 16), 2, 48)
    txt::char(45)
    txt::pad(mem::i32($app_time + 12), 2, 48)
    txt::char(32)
    txt::pad(mem::i32($app_time), 2, 48)
    txt::char(58)
    txt::pad(mem::i32($app_time + 4), 2, 48)
    txt::char(58)
    txt::pad(mem::i32($app_time + 8), 2, 48)
    app::say(0)
}

def app::feature($bit $[number], $label $[raw::Block]) :: {
    if raw::bit_and(->a:mem::u32($app_si + 64), ->b:$bit) !~ 0 :: {
        txt::add($label)
    }
}

def app::cmd_cpu() :: {
    app::begin()
    txt::str(app::brand(cs::z(raw::static(->text:"unknown\u{0}"))))
    app::say(0)
    app::begin()
    txt::add(raw::static(->text:"vendor "))
    txt::str($app_si)
    txt::add(raw::static(->text:", TSC "))
    txt::int(num::div(mem::u64($app_si + 120), 1000))
    txt::add(raw::static(->text:" MHz"))
    app::say(2)
    app::begin()
    txt::add(raw::static(->text:"features:"))
    app::feature(1, raw::static(->text:" sse2"))
    app::feature(2, raw::static(->text:" sse4.1"))
    app::feature(4, raw::static(->text:" sse4.2"))
    app::feature(8, raw::static(->text:" avx"))
    app::feature(16, raw::static(->text:" avx2"))
    app::feature(32, raw::static(->text:" nx"))
    app::feature(64, raw::static(->text:" pat"))
    app::feature(512, raw::static(->text:" 1gb-pages"))
    app::say(2)
}

def app::cmd_mem() :: {
    app::begin()
    txt::add(raw::static(->text:"usable RAM "))
    txt::kib(mem::u64($app_si + 72))
    txt::add(raw::static(->text:", above 4 GiB "))
    txt::kib(mem::u64($app_si + 80))
    txt::add(raw::static(->text:", mapped "))
    txt::kib(mem::u64($app_si + 88))
    app::say(0)
    app::begin()
    txt::add(raw::static(->text:"UI heap "))
    txt::bytes(heap::used())
    txt::add(raw::static(->text:" of "))
    txt::bytes(heap::size())
    txt::add(raw::static(->text:", "))
    txt::int(ttf::cached())
    txt::add(raw::static(->text:" cached glyphs"))
    app::say(0)
}

def app::cmd_ls() :: {
    for $i in 0 to os::module_count() :: {
        $module = os::module_at($i)
        txt::begin($app_a, 32)
        txt::bytes(mem::u64($module + 16))
        app::begin()
        txt::str($app_a)
        txt::add(raw::static(->text:"  "))
        txt::str(mem::u64($module))
        app::say(0)
    }
}

@unsafe
def app::theme_argument($arg $[number]) -> $[number] :: {
    $view $[raw::Block] >> raw::map(->address:$arg, ->length:cs::len($arg) + 1)
    return fos::app_theme_value($view)
}

@unsafe
def app::accent_argument($arg $[number]) -> $[number] :: {
    $view $[raw::Block] >> raw::map(->address:$arg, ->length:cs::len($arg) + 1)
    return fos::app_accent_index($view)
}

@unsafe
def app::app_argument($arg $[number]) -> $[number] :: {
    $view $[raw::Block] >> raw::map(->address:$arg, ->length:cs::len($arg) + 1)
    return fos::app_lookup($view)
}

def app::accent_color($i $[number]) -> $[number] :: {
    if $i ~ 0 :: {
        return col::rgb(61, 174, 233)
    }
    if $i ~ 1 :: {
        return col::rgb(26, 188, 156)
    }
    if $i ~ 2 :: {
        return col::rgb(39, 174, 96)
    }
    if $i ~ 3 :: {
        return col::rgb(246, 116, 0)
    }
    if $i ~ 4 :: {
        return col::rgb(218, 68, 83)
    }
    return col::rgb(155, 89, 182)
}

def app::cmd_set($operation $[number], $arg $[number]) :: {
    if $operation ~ 11 :: {
        $theme = app::theme_argument($arg)
        if $theme >= 0 :: {
            desk::theme_apply($theme ~ 1)
        } else :: {
            app::tprint(3, cs::z(raw::static(->text:"usage: theme light|dark\u{0}")))
        }
    } else if $operation ~ 12 :: {
        $index = app::accent_argument($arg)
        if $index >= 0 :: {
            desk::accent_set(app::accent_color($index))
        } else :: {
            app::tprint(3, cs::z(raw::static(->text:"usage: accent blue|teal|green|orange|red|purple\u{0}")))
        }
    } else if $operation ~ 13 :: {
        desk::next_wallpaper()
    } else :: {
        $target = app::app_argument($arg)
        if $target >= 0 :: {
            desk::open_app($target)
        } else :: {
            app::tprint(3, cs::z(raw::static(->text:"unknown application\u{0}")))
        }
    }
}

def app::cmd_report($operation $[number]) :: {
    if $operation ~ 5 :: {
        app::cmd_info()
    } else if $operation ~ 6 :: {
        app::cmd_uptime()
    } else if $operation ~ 7 :: {
        app::cmd_date()
    } else if $operation ~ 8 :: {
        app::cmd_cpu()
    } else if $operation ~ 9 :: {
        app::cmd_mem()
    } else :: {
        app::cmd_ls()
    }
}

@unsafe
def app::term_exec($command $[number]) :: {
    $view $[raw::Block] >> raw::map(->address:$command, ->length:96)
    $arg = $command + fos::app_term_split($view)
    $operation = fos::app_term_command($view)
    os::sysinfo($app_si)
    if mem::u8($command) ~ 0 :: {
        return
    }
    if $operation ~ 1 :: {
        app::cmd_help()
    } else if $operation ~ 2 :: {
        mem::puti($app_tl_n, 0)
    } else if $operation ~ 3 :: {
        app::tprint(0, $arg)
    } else if $operation ~ 4 :: {
        app::begin()
        txt::add(raw::static(->text:"FOS "))
        txt::str(app::version())
        txt::add(raw::static(->text:" x86_64 Fabric"))
        app::say(0)
    } else if $operation >= 5 and $operation <= 10 :: {
        app::cmd_report($operation)
    } else if $operation >= 11 and $operation <= 14 :: {
        app::cmd_set($operation, $arg)
    } else if $operation ~ 15 :: {
        os::reboot()
    } else if $operation ~ 16 :: {
        os::poweroff()
    } else if $operation ~ 17 :: {
        os::crash()
    } else :: {
        app::begin()
        txt::str($command)
        txt::add(raw::static(->text:": command not found"))
        app::say(3)
    }
}

def app::term_prompt($c $[number], $y $[number], $lh $[number]) :: {
    $left = box::x($c) + 12
    $after = gfx::text($d_font_mono, 14, $left, $y, cs::z(raw::static(->text:"fos@fos:~$ \u{0}")), col::rgb(98, 220, 150))
    $length = mem::i32($app_state)
    $position = mem::i32($app_state + 4)
    mem::copy($app_pre, $app_input, $position)
    mem::put8($app_pre + $position, 0)
    gfx::text($d_font_mono, 14, $after, $y, $app_input, th::term_fg())
    $cursor = $after + ttf::width($d_font_mono, 14, $app_pre)
    if $d_blink :: {
        gfx::fill($cursor, $y + 1, ttf::width($d_font_mono, 14, cs::z(raw::static(->text:"M\u{0}"))), $lh - 2, col::with_alpha(th::term_fg(), 200))
        if $position < $length :: {
            mem::put8($app_pre, mem::u8($app_input + $position))
            mem::put8($app_pre + 1, 0)
            gfx::text($d_font_mono, 14, $cursor, $y, $app_pre, th::term_bg())
        }
    }
}

def app::term_draw($c $[number]) :: {
    app::term_boot()
    ui::content_bg($c, th::term_bg())
    $lh = ttf::line($d_font_mono, 14) + 2
    $rows = num::div(box::h($c) - 24, $lh)
    if $rows < 1 :: {
        $rows = 1
    }
    $count = mem::i32($app_tl_n)
    $i = calc::max(->a:$count + 1 - $rows - mem::i32($app_state + 16), ->b:0)
    $y = box::y($c) + 12
    $bottom = box::y($c) + box::h($c)
    while $i < $count and $y + $lh <= $bottom :: {
        gfx::text($d_font_mono, 14, box::x($c) + 12, $y, $app_tl + $i * 120, app::term_color(mem::u8($app_tl_col + $i)))
        $i += 1
        $y += $lh
    }
    if $i ~ $count and $y + $lh <= $bottom + $lh :: {
        app::term_prompt($c, $y, $lh)
    }
}

def app::echo_command($interrupted $[bool]) :: {
    app::begin()
    txt::add(raw::static(->text:"fos@fos:~$ "))
    txt::str($app_command)
    if $interrupted :: {
        txt::add(raw::static(->text:"^C"))
    }
    app::say(0)
}

@unsafe
def app::term_step() -> $[number] :: {
    $input $[raw::Block] >> raw::map(->address:$app_input, ->length:96)
    $history $[raw::Block] >> raw::map(->address:$app_hist, ->length:960)
    $state $[raw::Block] >> raw::map(->address:$app_state, ->length:28)
    $count $[raw::Block] >> raw::map(->address:$app_tl_n, ->length:4)
    return fos::app_terminal_key($input, $history, $state, $count)
}

def app::term_key($key $[number]) :: {
    if $key ~ 10 or ($d_ctrl and ($key ~ 99 or $key ~ 67)) :: {
        mem::copy($app_command, $app_input, 96)
    }
    mem::puti($app_state + 20, $key)
    $control = 0
    if $d_ctrl :: {
        $control = 1
    }
    mem::puti($app_state + 24, $control)
    $action = app::term_step()
    if $action ~ 2 :: {
        mem::puti($app_tl_n, 0)
    } else if $action ~ 3 :: {
        app::echo_command(true)
    } else if $action ~ 1 :: {
        app::echo_command(false)
        app::term_exec($app_command)
    }
}

def app::file_icon($name $[number]) -> $[number] :: {
    if cs::ends($name, cs::z(raw::static(->text:".png\u{0}"))) :: {
        return cs::z(raw::static(->text:"image\u{0}"))
    }
    if cs::ends($name, cs::z(raw::static(->text:".ttf\u{0}"))) :: {
        return cs::z(raw::static(->text:"text\u{0}"))
    }
    return cs::z(raw::static(->text:"binary\u{0}"))
}

def app::size_text($count $[number]) :: {
    txt::begin($app_a, 32)
    txt::bytes($count)
}

def app::file_row($i $[number], $x $[number], $y $[number], $list_w $[number]) :: {
    $module = os::module_at($i)
    $name = mem::u64($module)
    $r = box::new($x + 4, $y, $list_w - 8, 28)
    $hovered = ui::widget(200 + $i, $r)
    if $i ~ mem::i32($app_files_sel) :: {
        gfx::round($x + 4, $y, $list_w - 8, 28, 5, col::with_alpha($d_accent, 70))
    } else if $hovered :: {
        gfx::round($x + 4, $y, $list_w - 8, 28, 5, th::button_hover())
    }
    icon::draw(app::file_icon($name), $x + 12, $y + 3, 22, 0)
    ttf::fit($d_font_ui, 13, $name, $list_w - 150, $app_label, 64)
    gfx::text($d_font_ui, 13, $x + 42, $y + 5, $app_label, th::text())
    app::size_text(mem::u64($module + 16))
    gfx::text($d_font_ui, 12, $x + 4 + $list_w - 8 - 6 - ttf::width($d_font_ui, 12, $app_a), $y + 6, $app_a, th::dim())
}

def app::load_preview($i $[number]) :: {
    img::free($app_preview_img)
    $app_preview_img = 0
    $app_preview_font = 0
    $app_preview_idx = $i
    $module = os::module_at($i)
    $name = mem::u64($module)
    if cs::ends($name, cs::z(raw::static(->text:".png\u{0}"))) :: {
        $app_preview_img = png::decode(mem::u64($module + 8), mem::u64($module + 16))
    } else if cs::ends($name, cs::z(raw::static(->text:".ttf\u{0}"))) :: {
        $app_preview_font = ttf::load(mem::u64($module + 8), mem::u64($module + 16))
    }
}

def app::preview_image($x $[number], $y $[number], $w $[number], $h $[number]) :: {
    $iw = mem::i32($app_preview_img)
    $ih = mem::i32($app_preview_img + 4)
    $dw = $iw
    $dh = $ih
    if $dw > $w - 16 :: {
        $dh = num::div($dh * ($w - 16), $dw)
        $dw = $w - 16
    }
    if $dh > $h - 16 :: {
        $dw = num::div($dw * ($h - 16), $dh)
        $dh = $h - 16
    }
    if $dw >= $iw :: {
        gfx::image($app_preview_img, $x + num::div($w - $iw, 2), $y + num::div($h - $ih, 2))
        return
    }
    if $app_scaled_for !~ $app_preview_img or $app_scaled_w !~ $dw :: {
        img::free($app_scaled)
        $app_scaled = img::resize($app_preview_img, $dw, $dh)
        $app_scaled_for = $app_preview_img
        $app_scaled_w = $dw
    }
    if $app_scaled !~ 0 :: {
        gfx::image($app_scaled, $x + num::div($w - $dw, 2), $y + num::div($h - $dh, 2))
    }
}

def app::preview_type($x $[number], $y $[number]) :: {
    gfx::text($app_preview_font, 14, $x, $y, cs::z(raw::static(->text:"The quick brown fox jumps over the lazy dog\u{0}")), th::text())
    gfx::text($app_preview_font, 22, $x, $y + 28, cs::z(raw::static(->text:"Sphinx of black quartz, judge my vow\u{0}")), th::text())
    gfx::text($app_preview_font, 32, $x, $y + 68, cs::z(raw::static(->text:"ABCDEFG abcdefg\u{0}")), th::text())
    gfx::text($app_preview_font, 20, $x, $y + 116, cs::z(raw::static(->text:"0123456789 !?&@#%()[]{}\u{0}")), th::dim())
}

def app::preview_info($size $[number]) :: {
    app::size_text($size)
    txt::begin($app_line, 96)
    if $app_preview_img !~ 0 :: {
        txt::add(raw::static(->text:"PNG image, "))
        txt::int(mem::i32($app_preview_img))
        txt::add(raw::static(->text:" x "))
        txt::int(mem::i32($app_preview_img + 4))
        txt::add(raw::static(->text:", "))
    } else if $app_preview_font !~ 0 :: {
        txt::add(raw::static(->text:"TrueType font, "))
    } else :: {
        txt::add(raw::static(->text:"Binary module, "))
    }
    txt::str($app_a)
}

def app::preview($x $[number], $y $[number], $w $[number], $h $[number]) :: {
    $selected = mem::i32($app_files_sel)
    $module = os::module_at($selected)
    if $app_preview_idx !~ $selected :: {
        app::load_preview($selected)
    }
    ttf::fit($d_font_bold, 15, mem::u64($module), $w - 32, $app_label, 64)
    gfx::text($d_font_bold, 15, $x + 16, $y + 14, $app_label, th::text())
    app::preview_info(mem::u64($module + 16))
    gfx::text($d_font_ui, 12, $x + 16, $y + 38, $app_line, th::dim())
    $bx = $x + 16
    $by = $y + 66
    $bw = $w - 32
    $bh = $h - 82
    if $bw < 20 or $bh < 20 :: {
        return
    }
    gfx::round_border($bx, $by, $bw, $bh, 6, th::window(), th::sep())
    $saved = gfx::clip()
    gfx::set_clip(box::intersect($saved, box::new($bx, $by, $bw, $bh)))
    if $app_preview_img !~ 0 :: {
        app::preview_image($bx, $by, $bw, $bh)
    } else if $app_preview_font !~ 0 :: {
        app::preview_type($bx + 14, $by + 14)
    } else :: {
        gfx::text($d_font_ui, 13, $bx + 14, $by + 14, cs::z(raw::static(->text:"No preview available for this module.\u{0}")), th::dim())
    }
    gfx::set_clip($saved)
}

def app::files_draw($c $[number]) :: {
    ui::content_bg($c, th::view())
    $n = os::module_count()
    $x = box::x($c)
    $y = box::y($c)
    $w = box::w($c)
    $h = box::h($c)
    $list_w = num::div($w * 11, 20)
    if $list_w < 240 :: {
        $list_w = 240
        if $w < 520 :: {
            $list_w = $w
        }
    }
    gfx::fill($x, $y, $list_w, 30, th::window())
    gfx::fill($x, $y + 29, $list_w, 1, th::sep())
    gfx::text($d_font_bold, 12, $x + 44, $y + 7, cs::z(raw::static(->text:"Name\u{0}")), th::dim())
    gfx::text($d_font_bold, 12, $x + $list_w - 80, $y + 7, cs::z(raw::static(->text:"Size\u{0}")), th::dim())
    gfx::fill($x + $list_w, $y, 1, $h, th::sep())
    $saved = gfx::clip()
    gfx::set_clip(box::intersect($saved, box::new($x, $y + 30, $list_w, $h - 30)))
    for $i in 0 to $n :: {
        app::file_row($i, $x, $y + 30 + $i * 30, $list_w)
    }
    gfx::set_clip($saved)
    $px = $x + $list_w + 1
    if $n ~ 0 :: {
        gfx::text($d_font_ui, 14, $px + 20, $y + 20, cs::z(raw::static(->text:"No boot modules were loaded.\u{0}")), th::dim())
        return
    }
    if mem::i32($app_files_sel) >= $n :: {
        mem::puti($app_files_sel, $n - 1)
    }
    app::preview($px, $y, $w - $list_w - 1, $h)
}

@unsafe
def app::files_widget($id $[number]) :: {
    $selection $[raw::Block] >> raw::map(->address:$app_files_sel, ->length:4)
    fos::app_files_widget($selection, $id)
}

@unsafe
def app::files_key($key $[number]) :: {
    $selection $[raw::Block] >> raw::map(->address:$app_files_sel, ->length:4)
    fos::app_files_key($selection, $key, os::module_count())
}

def app::card($x $[number], $y $[number], $w $[number], $h $[number], $title $[number]) :: {
    gfx::round_border($x, $y, $w, $h, 8, th::window(), th::sep())
    gfx::text($d_font_bold, 13, $x + 14, $y + 10, $title, th::dim())
}

def app::chip($x $[number], $y $[number], $label $[number], $bit $[number]) -> $[number] :: {
    $on = raw::bit_and(->a:mem::u32($app_si + 64), ->b:$bit) !~ 0
    $w = ttf::width($d_font_ui, 11, $label) + 16
    $back = th::button_hover()
    $ink = th::dim()
    if $on :: {
        $back = col::with_alpha($d_accent, 60)
        $ink = th::text()
    }
    gfx::round($x, $y, $w, 20, 10, $back)
    gfx::text($d_font_ui, 11, $x + 8, $y + 2, $label, $ink)
    return $x + $w + 6
}

def app::bar($x $[number], $y $[number], $w $[number], $h $[number], $percent $[number]) :: {
    gfx::round($x, $y, $w, $h, num::div($h, 2), th::sep())
    $fill = num::div($w * $percent, 100)
    if $fill < $h and $percent > 0 :: {
        $fill = $h
    }
    if $fill > $w :: {
        $fill = $w
    }
    if $percent > 0 :: {
        gfx::round($x, $y, $fill, $h, num::div($h, 2), $d_accent)
    }
}

def app::card_value($x $[number], $y $[number]) :: {
    gfx::text($d_font_bold, 15, $x + 14, $y + 32, $app_line, th::text())
}

def app::card_note($x $[number], $y $[number]) :: {
    gfx::text($d_font_ui, 12, $x + 14, $y, $app_line, th::dim())
}

def app::monitor_cpu($x $[number], $y $[number], $w $[number]) :: {
    app::card($x, $y, $w, 112, cs::z(raw::static(->text:"PROCESSOR\u{0}")))
    ttf::fit($d_font_bold, 15, app::brand(cs::z(raw::static(->text:"Unknown CPU\u{0}"))), $w - 28, $app_line, 96)
    app::card_value($x, $y)
    txt::begin($app_line, 96)
    txt::str($app_si)
    txt::add(raw::static(->text:"  -  TSC "))
    txt::int(num::div(mem::u64($app_si + 120), 1000))
    txt::add(raw::static(->text:" MHz"))
    app::card_note($x, $y + 56)
    $cx = app::chip($x + 14, $y + 80, cs::z(raw::static(->text:"SSE2\u{0}")), 1)
    $cx = app::chip($cx, $y + 80, cs::z(raw::static(->text:"SSE4.1\u{0}")), 2)
    $cx = app::chip($cx, $y + 80, cs::z(raw::static(->text:"AVX\u{0}")), 8)
    $cx = app::chip($cx, $y + 80, cs::z(raw::static(->text:"NX\u{0}")), 32)
    app::chip($cx, $y + 80, cs::z(raw::static(->text:"PAT\u{0}")), 64)
}

def app::monitor_memory($x $[number], $y $[number], $w $[number]) :: {
    app::card($x, $y, $w, 112, cs::z(raw::static(->text:"MEMORY\u{0}")))
    txt::begin($app_line, 96)
    txt::kib(mem::u64($app_si + 72))
    txt::add(raw::static(->text:" usable"))
    app::card_value($x, $y)
    txt::begin($app_line, 96)
    txt::add(raw::static(->text:"Above 4 GiB: "))
    txt::kib(mem::u64($app_si + 80))
    txt::add(raw::static(->text:"  -  mapped: "))
    txt::kib(mem::u64($app_si + 88))
    app::card_note($x, $y + 56)
    $percent = 0
    if heap::size() > 0 :: {
        $percent = num::div(heap::used() * 100, heap::size())
    }
    app::bar($x + 14, $y + 82, $w - 28, 8, $percent)
    txt::begin($app_line, 96)
    txt::add(raw::static(->text:"UI heap "))
    txt::bytes(heap::used())
    txt::add(raw::static(->text:" / "))
    txt::bytes(heap::size())
    gfx::text($d_font_ui, 11, $x + 14, $y + 94, $app_line, th::dim())
}

def app::monitor_display($x $[number], $y $[number], $w $[number]) :: {
    app::card($x, $y, $w, 92, cs::z(raw::static(->text:"DISPLAY\u{0}")))
    txt::begin($app_line, 96)
    txt::int(mem::i32($app_si + 96))
    txt::add(raw::static(->text:" x "))
    txt::int(mem::i32($app_si + 100))
    txt::add(raw::static(->text:", "))
    txt::int(mem::i32($app_si + 108))
    txt::add(raw::static(->text:" bpp"))
    app::card_value($x, $y)
    txt::begin($app_line, 96)
    txt::add(raw::static(->text:"Pitch "))
    txt::int(mem::i32($app_si + 104))
    txt::add(raw::static(->text:" bytes  -  framebuffer "))
    if mem::i32($app_si + 112) !~ 0 :: {
        txt::add(raw::static(->text:"write-combining"))
    } else :: {
        txt::add(raw::static(->text:"uncached default"))
    }
    app::card_note($x, $y + 58)
}

def app::monitor_session($x $[number], $y $[number], $w $[number]) :: {
    app::card($x, $y, $w, 92, cs::z(raw::static(->text:"SESSION\u{0}")))
    $s = app::seconds_up()
    txt::begin($app_line, 96)
    txt::add(raw::static(->text:"Up "))
    txt::int(num::div($s, 3600))
    txt::char(58)
    txt::pad(num::div($s, 60) % 60, 2, 48)
    txt::char(58)
    txt::pad($s % 60, 2, 48)
    app::card_value($x, $y)
    txt::begin($app_line, 96)
    txt::int(os::ticks())
    txt::add(raw::static(->text:" PIT ticks  -  "))
    txt::int(ttf::cached())
    txt::add(raw::static(->text:" glyphs cached"))
    app::card_note($x, $y + 58)
}

def app::frame_cost($i $[number]) -> $[number] :: {
    return mem::u32($d_history + ($d_history_head + $i) % 120 * 4)
}

def app::monitor_frames($x $[number], $y $[number], $w $[number], $h $[number]) :: {
    app::card($x, $y, $w, $h, cs::z(raw::static(->text:"FRAME COST (ms per redraw)\u{0}")))
    $peak = 4
    $sum = 0
    for $i in 0 to 120 :: {
        $v = mem::u32($d_history + $i * 4)
        $peak = calc::max(->a:$peak, ->b:$v)
        $sum += $v
    }
    txt::begin($app_line, 96)
    txt::add(raw::static(->text:"last "))
    txt::int(app::frame_cost(119))
    txt::add(raw::static(->text:"  avg "))
    txt::int(num::div($sum, 120))
    txt::add(raw::static(->text:"  peak "))
    txt::int($peak)
    gfx::text($d_font_ui, 12, $x + $w - 14 - ttf::width($d_font_ui, 12, $app_line), $y + 10, $app_line, th::dim())
    $left = $x + 14
    $top = $y + 36
    $pw = $w - 28
    $ph = $h - 50
    gfx::fill($left, $top + $ph, $pw, 1, th::sep())
    $step = calc::max(->a:num::div($pw, 120), ->b:1)
    $thick = 1
    if $step > 1 :: {
        $thick = $step - 1
    }
    $ink = col::with_alpha($d_accent, 200)
    for $i in 0 to 120 :: {
        $v = app::frame_cost($i)
        $bar = num::div($v * $ph, $peak)
        if $v > 0 and $bar < 2 :: {
            $bar = 2
        }
        gfx::fill($left + $i * $step, $top + $ph - $bar, $thick, $bar, $ink)
    }
}

def app::monitor_draw($c $[number]) :: {
    ui::content_bg($c, th::view())
    os::sysinfo($app_si)
    $x = box::x($c)
    $y = box::y($c)
    $w = box::w($c)
    $h = box::h($c)
    $cw = num::div($w - 42, 2)
    if $cw < 200 :: {
        $cw = $w - 28
    }
    $x1 = $x + 14
    $two = $w - 42 >= 400
    $wide = $w - 28
    if $two :: {
        $wide = $cw
    }
    app::monitor_cpu($x1, $y + 14, $wide)
    $mx = $x1
    $my = $y + 14 + 112 + 14
    if $two :: {
        $mx = $x + 28 + $cw
        $my = $y + 14
    }
    app::monitor_memory($mx, $my, $wide)
    $row = $y + 14 + 112 + 14
    if not $two :: {
        $row = $my + 112 + 14
    }
    app::monitor_display($x1, $row, $wide)
    $ux = $x1
    $uy = $row + 92 + 14
    if $two :: {
        $ux = $x + 28 + $cw
        $uy = $row
    }
    app::monitor_session($ux, $uy, $wide)
    $gy = $uy + 92 + 14
    if $two :: {
        $gy = $row + 92 + 14
    }
    $gh = $y + $h - $gy - 14
    if $gh < 70 :: {
        return
    }
    app::monitor_frames($x1, $gy, $w - 28, $gh)
}

def app::task_row($i $[number], $x $[number], $y $[number], $w $[number]) :: {
    $window = win::at($i)
    $r = box::new($x, $y, $w, 46)
    if ui::widget(400 + $i, $r) :: {
        gfx::round($x, $y, $w, 46, 6, th::button_hover())
    }
    $app = win::app($window)
    icon::draw(app::icon($app), $x + 10, $y + 7, 32, 0)
    gfx::text($d_font_ui, 14, $x + 54, $y + 6, app::name($app), th::text())
    $seconds = num::div(os::ms() - mem::u64($window + 48), 1000)
    txt::begin($app_line, 96)
    if win::minimized($window) :: {
        txt::add(raw::static(->text:"Minimized"))
    } else :: {
        txt::add(raw::static(->text:"Running"))
    }
    txt::add(raw::static(->text:"  -  running "))
    txt::int($seconds)
    txt::add(raw::static(->text:" s"))
    gfx::text($d_font_ui, 12, $x + 54, $y + 26, $app_line, th::dim())
    ui::button(300 + $i, box::new($x + $w - 104, $y + 8, 96, 30), cs::z(raw::static(->text:"End Task\u{0}")), false)
}

def app::tasks_draw($c $[number]) :: {
    ui::content_bg($c, th::view())
    $x = box::x($c)
    $y = box::y($c)
    $w = box::w($c)
    $n = 0
    for $i in 0 to 12 :: {
        if win::open(win::at($i)) :: {
            $n += 1
        }
    }
    app::size_text(heap::used())
    txt::begin($app_line, 96)
    txt::int($n)
    txt::add(raw::static(->text:" applications running  -  UI heap in use: "))
    txt::str($app_a)
    gfx::text($d_font_ui, 13, $x + 18, $y + 14, $app_line, th::dim())
    gfx::fill($x + 12, $y + 42, $w - 24, 1, th::sep())
    $row = $y + 50
    for $i in 0 to 12 :: {
        if win::open(win::at($i)) :: {
            app::task_row($i, $x + 12, $row, $w - 24)
            $row += 50
        }
    }
    if $n ~ 0 :: {
        gfx::text($d_font_ui, 14, $x + 18, $y + 60, cs::z(raw::static(->text:"No applications are running.\u{0}")), th::dim())
    }
}

def app::tasks_widget($id $[number]) :: {
    if $id >= 300 and $id < 312 :: {
        desk::close_window($id - 300)
    } else if $id >= 400 and $id < 412 :: {
        mem::puti(win::at($id - 400) + 24, 0)
        ui::damage_all()
    }
}

def app::label($x $[number], $y $[number], $value $[number]) :: {
    gfx::text($d_font_ui, 14, $x, $y + 6, $value, th::text())
}

def app::heading($x $[number], $y $[number], $w $[number], $value $[number]) :: {
    gfx::text($d_font_bold, 16, $x + 24, $y, $value, th::text())
    gfx::fill($x + 24, $y + 26, $w - 48, 1, th::sep())
}

def app::choice($id $[number], $x $[number], $y $[number], $w $[number], $value $[number], $selected $[bool]) :: {
    ui::button($id, box::new($x, $y, $w, 32), $value, $selected)
}

def app::swatch($i $[number], $x $[number], $y $[number]) :: {
    $hovered = ui::widget(110 + $i, box::new($x, $y, 32, 32))
    $radius = 14
    if $hovered :: {
        $radius = 16
    }
    gfx::circle($x + 16, $y + 16, $radius, app::accent_color($i))
    if app::accent_color($i) ~ $d_accent :: {
        gfx::circle($x + 16, $y + 16, 5, 4294967295)
    }
}

def app::wallpaper_choice($i $[number], $x $[number], $y $[number]) :: {
    $hovered = ui::widget(120 + $i, box::new($x, $y, 108, 62))
    $thumb = wall::thumb($i)
    $ring = 0
    if $i ~ $d_wall_index :: {
        $ring = $d_accent
    } else if $hovered :: {
        $ring = th::sep()
    }
    gfx::round_border($x - 3, $y - 3, 114, 68, 6, $ring, 0)
    if $thumb !~ 0 :: {
        $slot = $app_thumbs + $i * 8
        if mem::u64($slot) ~ 0 :: {
            mem::put64($slot, img::resize($thumb, 108, 62))
        }
        if mem::u64($slot) !~ 0 :: {
            gfx::image(mem::u64($slot), $x, $y)
        }
    }
    $ink = th::dim()
    if $i ~ $d_wall_index :: {
        $ink = th::text()
    }
    gfx::text($d_font_ui, 11, $x, $y + 66, wall::name($i), $ink)
}

def app::appearance($x $[number], $y $[number], $w $[number]) :: {
    $cx = $x + 190
    app::heading($x, $y, $w, cs::z(raw::static(->text:"Appearance\u{0}")))
    app::label($x + 24, $y + 38, cs::z(raw::static(->text:"Color scheme\u{0}")))
    app::choice(100, $cx, $y + 38, 130, cs::z(raw::static(->text:"Breeze Light\u{0}")), not $d_dark)
    app::choice(101, $cx + 138, $y + 38, 130, cs::z(raw::static(->text:"Breeze Dark\u{0}")), $d_dark)
    app::label($x + 24, $y + 86, cs::z(raw::static(->text:"Accent color\u{0}")))
    for $i in 0 to 6 :: {
        app::swatch($i, $cx + $i * 42, $y + 86)
    }
    app::label($x + 24, $y + 156, cs::z(raw::static(->text:"Wallpaper\u{0}")))
    for $i in 0 to calc::min(->a:$d_wall_count, ->b:4) :: {
        app::wallpaper_choice($i, $cx + $i * 120, $y + 134)
    }
}

def app::panel_settings($x $[number], $y $[number], $w $[number]) :: {
    $cx = $x + 190
    $top = mem::i32($d_panel_top) !~ 0
    $size = mem::i32($d_panel_size)
    app::heading($x, $y, $w, cs::z(raw::static(->text:"Panel\u{0}")))
    app::label($x + 24, $y + 38, cs::z(raw::static(->text:"Position\u{0}")))
    app::choice(130, $cx, $y + 38, 90, cs::z(raw::static(->text:"Top\u{0}")), $top)
    app::choice(131, $cx + 98, $y + 38, 90, cs::z(raw::static(->text:"Bottom\u{0}")), not $top)
    app::label($x + 24, $y + 86, cs::z(raw::static(->text:"Size\u{0}")))
    app::choice(140, $cx, $y + 86, 90, cs::z(raw::static(->text:"Small\u{0}")), $size ~ 0)
    app::choice(141, $cx + 98, $y + 86, 90, cs::z(raw::static(->text:"Medium\u{0}")), $size ~ 1)
    app::choice(142, $cx + 196, $y + 86, 90, cs::z(raw::static(->text:"Large\u{0}")), $size ~ 2)
}

def app::clock_settings($x $[number], $y $[number], $w $[number]) :: {
    $cx = $x + 190
    $full = mem::i32($d_clock24) !~ 0
    $date = mem::i32($d_show_date) !~ 0
    app::heading($x, $y, $w, cs::z(raw::static(->text:"Clock\u{0}")))
    app::label($x + 24, $y + 38, cs::z(raw::static(->text:"Time format\u{0}")))
    app::choice(150, $cx, $y + 38, 110, cs::z(raw::static(->text:"24-hour\u{0}")), $full)
    app::choice(151, $cx + 118, $y + 38, 110, cs::z(raw::static(->text:"12-hour\u{0}")), not $full)
    app::label($x + 24, $y + 86, cs::z(raw::static(->text:"Show date\u{0}")))
    app::choice(160, $cx, $y + 86, 90, cs::z(raw::static(->text:"Shown\u{0}")), $date)
    app::choice(161, $cx + 98, $y + 86, 90, cs::z(raw::static(->text:"Hidden\u{0}")), not $date)
}

def app::settings_draw($c $[number]) :: {
    ui::content_bg($c, th::view())
    $x = box::x($c)
    $w = box::w($c)
    $y = box::y($c) + 14 - mem::i32($app_settings_scroll)
    app::appearance($x, $y, $w)
    app::panel_settings($x, $y + 234, $w)
    app::clock_settings($x, $y + 376, $w)
}

@unsafe
def app::settings_step($id $[number]) -> $[number] :: {
    $top $[raw::Block] >> raw::map(->address:$d_panel_top, ->length:4)
    $size $[raw::Block] >> raw::map(->address:$d_panel_size, ->length:4)
    $clock $[raw::Block] >> raw::map(->address:$d_clock24, ->length:4)
    $date $[raw::Block] >> raw::map(->address:$d_show_date, ->length:4)
    return fos::app_settings_action($top, $size, $clock, $date, $id)
}

def app::settings_widget($id $[number]) :: {
    $action = app::settings_step($id)
    if $action ~ 1 :: {
        desk::theme_apply(false)
    } else if $action ~ 2 :: {
        desk::theme_apply(true)
    } else if $action >= 100 and $action < 106 :: {
        desk::accent_set(app::accent_color($action - 100))
    } else if $action >= 200 and $action < 204 :: {
        wall::set($action - 200)
    } else if $action ~ 3 :: {
        desk::panel_apply()
    } else if $action ~ 4 :: {
        ui::damage_all()
    }
}

@unsafe
def app::settings_key($key $[number]) :: {
    $scroll $[raw::Block] >> raw::map(->address:$app_settings_scroll, ->length:4)
    fos::app_settings_key($scroll, $key)
}

def app::centered($font $[number], $size $[number], $cx $[number], $y $[number], $value $[number], $color $[number]) :: {
    gfx::text($font, $size, $cx - num::div(ttf::width($font, $size, $value), 2), $y, $value, $color)
}

def app::about_row($x $[number], $y $[number], $i $[number], $key $[number]) :: {
    gfx::text($d_font_ui, 13, $x + 18, $y + 14 + $i * 26, $key, th::dim())
    gfx::text($d_font_ui, 13, $x + 120, $y + 14 + $i * 26, $app_line, th::text())
}

def app::about_table($x $[number], $y $[number], $w $[number]) :: {
    gfx::round_border($x, $y, $w, 150, 8, th::window(), th::sep())
    txt::begin($app_line, 96)
    txt::add(raw::static(->text:"FOS "))
    txt::str(app::version())
    txt::add(raw::static(->text:" (x86-64, Multiboot via GRUB)"))
    app::about_row($x, $y, 0, cs::z(raw::static(->text:"Kernel\u{0}")))
    ttf::fit($d_font_ui, 13, app::brand(cs::z(raw::static(->text:"unknown\u{0}"))), $w - 140, $app_line, 96)
    app::about_row($x, $y, 1, cs::z(raw::static(->text:"Processor\u{0}")))
    txt::begin($app_line, 96)
    txt::kib(mem::u64($app_si + 72))
    txt::add(raw::static(->text:" usable"))
    app::about_row($x, $y, 2, cs::z(raw::static(->text:"Memory\u{0}")))
    txt::begin($app_line, 96)
    txt::int(mem::i32($app_si + 96))
    txt::add(raw::static(->text:" x "))
    txt::int(mem::i32($app_si + 100))
    txt::add(raw::static(->text:", "))
    txt::int(mem::i32($app_si + 108))
    txt::add(raw::static(->text:" bpp framebuffer"))
    app::about_row($x, $y, 3, cs::z(raw::static(->text:"Graphics\u{0}")))
    txt::begin($app_line, 96)
    txt::int(os::module_count())
    txt::add(raw::static(->text:" GRUB boot modules"))
    app::about_row($x, $y, 4, cs::z(raw::static(->text:"Assets\u{0}")))
}

def app::about_draw($c $[number]) :: {
    ui::content_bg($c, th::view())
    $x = box::x($c)
    $y = box::y($c)
    $w = box::w($c)
    $cx = $x + num::div($w, 2)
    icon::draw(cs::z(raw::static(->text:"computer\u{0}")), $cx - 40, $y + 22, 80, 0)
    app::centered($d_font_bold, 26, $cx, $y + 112, cs::z(raw::static(->text:"FOS\u{0}")), th::text())
    txt::begin($app_line, 96)
    txt::add(raw::static(->text:"Fabric Operating System "))
    txt::str(app::version())
    app::centered($d_font_ui, 14, $cx, $y + 148, $app_line, th::dim())
    os::sysinfo($app_si)
    app::about_table($x + 24, $y + 186, $w - 48)
    app::centered($d_font_ui, 12, $cx, $y + 354, cs::z(raw::static(->text:"Typeface: Noto Sans (SIL Open Font License 1.1)\u{0}")), th::dim())
    app::centered($d_font_ui, 12, $cx, $y + 374, cs::z(raw::static(->text:"Icons and pointer: KDE Breeze (LGPL)\u{0}")), th::dim())
}


^ The FOS desktop: window manager, panel, launcher, menus, input and the main loop.

$d_wins = 0
$d_zorder = 0
$d_zcount = 0
$d_active = 0
$d_theme = 0
$d_dark = false
$d_accent = 4282232553
$d_font_ui = 0
$d_font_bold = 0
$d_font_mono = 0
$d_mouse_x = 0
$d_mouse_y = 0
$d_panel_top = 0
$d_panel_size = 0
$d_clock24 = 0
$d_show_date = 0
$d_ctrl = false
$d_alt = false
$d_shift = false
$d_history = 0
$d_history_head = 0
$d_boot_ms = 0
$d_wall_count = 0
$d_wall_index = 0
$d_sw = 0
$d_sh = 0
$d_damage = 0
$d_frame = 0
$d_wall = 0
$d_cursor = 0
$d_launcher = false
$d_ctx = false
$d_volume = false
$d_level = 65
$d_muted = false
$d_ctx_x = 0
$d_ctx_y = 0
$d_query = 0
$d_query_len = 0
$d_selection = 0
$d_list = 0
$d_desktop_sel = 0
$d_widgets = 0
$d_widget_count = 0
$d_cur_owner = 0
$d_hover_owner = 0
$d_hover_id = 0
$d_hover_dirty = false
$d_hover_rect = 0
$d_round = false
$d_icons = 0
$d_icon_count = 0
$d_wall_paths = 0
$d_wall_names = 0
$d_wall_thumbs = 0
$d_toast_title = 0
$d_toast_body = 0
$d_toast_until = 0
$d_drag = 0
$d_drag_x = 0
$d_drag_y = 0
$d_drag_max = false
$d_press_x = 0
$d_press_y = 0
$d_resize = 0
$d_zone = 0
$d_ox = 0
$d_oy = 0
$d_ow = 0
$d_oh = 0
$d_rx = 0
$d_ry = 0
$d_snap = 0
$d_last_ms = 0
$d_last_owner = 0
$d_last_id = 0
$d_last_x = 0
$d_last_y = 0
$d_buttons = 0
$d_mouse_state = 0
$d_e0 = false
$d_caps = false
$d_minute = 0
$d_rtc_at = 0
$d_now = 0
$d_second = 0
$d_blink_at = 0
$d_blink = true
$d_found = 0
$d_args = 0
$d_work = 0
$d_path = 0
$d_text = 0
$d_time = 0
$d_date = 0

def num::div($a $[number], $b $[number]) -> $[number] :: {
    return calc::trunc(->value:$a / $b)
}

def desk::allocate() :: {
    $g_boxes = heap::alloc(131072)
    $d_wins = mem::new(672)
    $d_zorder = mem::new(48)
    $d_zcount = mem::new(4)
    $d_active = mem::new(4)
    mem::puti($d_active, -1)
    $d_theme = mem::new(56)
    $d_panel_top = mem::new(4)
    $d_panel_size = mem::new(4)
    mem::puti($d_panel_size, 1)
    $d_clock24 = mem::new(4)
    mem::puti($d_clock24, 1)
    $d_show_date = mem::new(4)
    mem::puti($d_show_date, 1)
    $d_history = mem::new(480)
    $d_damage = mem::new(16)
    $d_frame = mem::new(16)
    $d_query = mem::new(48)
    $d_list = mem::new(24)
    $d_widgets = mem::new(9216)
    $d_widget_count = mem::new(4)
    $d_hover_rect = mem::new(16)
    $d_icons = mem::new(10240)
    $d_wall_paths = mem::new(64)
    $d_wall_names = mem::new(320)
    $d_wall_thumbs = mem::new(64)
    $d_toast_title = mem::new(48)
    $d_toast_body = mem::new(96)
    $d_mouse_state = mem::new(16)
    $d_now = mem::new(24)
    $d_found = mem::new(24)
    $d_args = mem::new(36)
    $d_work = mem::new(16)
    $d_path = mem::new(64)
    $d_text = mem::new(128)
    $d_time = mem::new(16)
    $d_date = mem::new(24)
    $d_desktop_sel = -1
    $d_drag = -1
    $d_resize = -1
    $d_minute = -1
}

def th::get($i $[number]) -> $[number] :: {
    return mem::u32($d_theme + $i * 4)
}

def th::window() -> $[number] :: {
    return th::get(0)
}

def th::view() -> $[number] :: {
    return th::get(1)
}

def th::text() -> $[number] :: {
    return th::get(2)
}

def th::dim() -> $[number] :: {
    return th::get(3)
}

def th::title() -> $[number] :: {
    return th::get(4)
}

def th::title_off() -> $[number] :: {
    return th::get(5)
}

def th::sep() -> $[number] :: {
    return th::get(6)
}

def th::panel() -> $[number] :: {
    return th::get(7)
}

def th::button() -> $[number] :: {
    return th::get(8)
}

def th::button_hover() -> $[number] :: {
    return th::get(9)
}

def th::field() -> $[number] :: {
    return th::get(10)
}

def th::popup() -> $[number] :: {
    return th::get(11)
}

def th::term_bg() -> $[number] :: {
    return th::get(12)
}

def th::term_fg() -> $[number] :: {
    return th::get(13)
}

def th::put($i $[number], $color $[number]) :: {
    mem::put32($d_theme + $i * 4, $color)
}

def th::light() :: {
    th::put(0, col::rgb(239, 240, 241))
    th::put(1, col::rgb(252, 252, 252))
    th::put(2, col::rgb(49, 54, 59))
    th::put(3, col::rgb(112, 125, 138))
    th::put(4, col::rgb(222, 225, 228))
    th::put(5, col::rgb(239, 240, 241))
    th::put(6, col::rgb(196, 201, 205))
    th::put(7, col::argb(238, 239, 240, 241))
    th::put(8, col::rgb(246, 247, 248))
    th::put(9, col::rgb(255, 255, 255))
    th::put(10, col::rgb(255, 255, 255))
    th::put(11, col::argb(250, 247, 248, 249))
    th::put(12, col::rgb(27, 30, 32))
    th::put(13, col::rgb(222, 226, 228))
}

def th::night() :: {
    th::put(0, col::rgb(49, 54, 59))
    th::put(1, col::rgb(35, 38, 41))
    th::put(2, col::rgb(239, 240, 241))
    th::put(3, col::rgb(161, 169, 177))
    th::put(4, col::rgb(35, 38, 41))
    th::put(5, col::rgb(49, 54, 59))
    th::put(6, col::rgb(77, 84, 90))
    th::put(7, col::argb(238, 35, 38, 41))
    th::put(8, col::rgb(59, 64, 69))
    th::put(9, col::rgb(72, 78, 84))
    th::put(10, col::rgb(27, 30, 32))
    th::put(11, col::argb(250, 41, 44, 48))
    th::put(12, col::rgb(20, 22, 24))
    th::put(13, col::rgb(222, 226, 228))
}

def desk::theme_apply($dark $[bool]) :: {
    $d_dark = $dark
    if $dark :: {
        th::night()
    } else :: {
        th::light()
    }
    $d_icon_count = 0
    ui::damage_all()
}

def desk::accent_set($color $[number]) :: {
    $d_accent = 4278190080 + $color % 16777216
    ui::damage_all()
}

def ui::damage($r $[number]) :: {
    $c = box::intersect($r, box::new(0, 0, $d_sw, $d_sh))
    if box::empty($c) :: {
        return
    }
    box::copy($d_damage, box::union($d_damage, $c))
}

def ui::damage_all() :: {
    box::set($d_damage, 0, 0, $d_sw, $d_sh)
}

@unsafe
def ui::begin($owner $[number]) :: {
    $d_cur_owner = $owner
    $widgets $[raw::Block] >> raw::map(->address:$d_widgets, ->length:9216)
    $count $[raw::Block] >> raw::map(->address:$d_widget_count, ->length:4)
    fos::ui_begin($widgets, $count, $owner)
}

@unsafe
def ui::widget($id $[number], $r $[number]) -> $[bool] :: {
    mem::puti($d_args, $d_cur_owner)
    mem::puti($d_args + 4, $id)
    mem::puti($d_args + 8, $d_hover_owner)
    mem::puti($d_args + 12, $d_hover_id)
    $widgets $[raw::Block] >> raw::map(->address:$d_widgets, ->length:9216)
    $count $[raw::Block] >> raw::map(->address:$d_widget_count, ->length:4)
    $rect $[raw::Block] >> raw::map(->address:$r, ->length:16)
    $arguments $[raw::Block] >> raw::map(->address:$d_args, ->length:16)
    return fos::ui_widget($widgets, $count, $rect, $arguments) ~ 1
}

def ui::text_y($font $[number], $size $[number], $r $[number]) -> $[number] :: {
    return box::y($r) + num::div(box::h($r) - ttf::line($font, $size), 2)
}

def ui::center($font $[number], $size $[number], $r $[number], $value $[number], $color $[number]) :: {
    gfx::text($font, $size, box::x($r) + num::div(box::w($r) - ttf::width($font, $size, $value), 2), ui::text_y($font, $size, $r), $value, $color)
}

def ui::button($id $[number], $r $[number], $label $[number], $selected $[bool]) -> $[bool] :: {
    $hovered = ui::widget($id, $r)
    $back = th::button()
    $edge = th::sep()
    $ink = th::text()
    if $selected :: {
        $back = $d_accent
        $edge = col::mix($d_accent, 4278190080, 40)
        $ink = 4294967295
    } else if $hovered :: {
        $back = th::button_hover()
        $edge = $d_accent
    }
    gfx::round_border(box::x($r), box::y($r), box::w($r), box::h($r), 5, $back, $edge)
    ui::center($d_font_ui, 13, $r, $label, $ink)
    return $hovered
}

def ui::content_bg($c $[number], $color $[number]) :: {
    $r = 0
    if $d_round :: {
        $r = 7
    }
    gfx::shape(box::x($c), box::y($c), box::w($c), box::h($c), 0, 0, $r, $r, $color, 0, 0)
}

def icon::entry($i $[number]) -> $[number] :: {
    return $d_icons + $i * 40
}

def icon::find($name $[number], $size $[number]) -> $[number] :: {
    for $i in 0 to $d_icon_count :: {
        $e = icon::entry($i)
        if mem::i32($e + 24) ~ $size and cs::eq($e, $name) :: {
            return $e
        }
    }
    return 0
}

def icon::remember($name $[number], $size $[number], $image $[number]) :: {
    if $d_icon_count >= 256 :: {
        return
    }
    $e = icon::entry($d_icon_count)
    $d_icon_count += 1
    txt::begin($e, 24)
    txt::str($name)
    mem::puti($e + 24, $size)
    mem::put64($e + 32, $image)
}

def icon::base($name $[number]) -> $[number] :: {
    $hit = icon::find($name, 0)
    if $hit !~ 0 :: {
        return mem::u64($hit + 32)
    }
    txt::begin($d_path, 48)
    txt::add(raw::static(->text:"icons/"))
    txt::str($name)
    txt::add(raw::static(->text:".png"))
    $module = os::module_find($d_path)
    $image = 0
    if $module !~ 0 :: {
        $image = png::decode(mem::u64($module + 8), mem::u64($module + 16))
    }
    icon::remember($name, 0, $image)
    return $image
}

def icon::get($name $[number], $size $[number]) -> $[number] :: {
    $hit = icon::find($name, $size)
    if $hit !~ 0 :: {
        return mem::u64($hit + 32)
    }
    $base = icon::base($name)
    if $base ~ 0 :: {
        return 0
    }
    if mem::i32($base) ~ $size :: {
        return $base
    }
    $scaled = img::resize($base, $size, $size)
    if $scaled !~ 0 :: {
        icon::remember($name, $size, $scaled)
    }
    return $scaled
}

def icon::draw($name $[number], $x $[number], $y $[number], $size $[number], $tint $[number]) :: {
    $image = icon::get($name, $size)
    if $image ~ 0 :: {
        return
    }
    if $tint !~ 0 :: {
        gfx::image_tint($image, $x, $y, $tint)
    } else if cs::starts($name, cs::z(raw::static(->text:"sym-\u{0}"))) :: {
        gfx::image_tint($image, $x, $y, th::text())
    } else :: {
        gfx::image($image, $x, $y)
    }
}

def icon::symbol($name $[raw::Block], $x $[number], $y $[number], $size $[number]) :: {
    icon::draw(cs::z($name), $x, $y, $size, 0)
}

def wall::name($i $[number]) -> $[number] :: {
    return $d_wall_names + $i * 40
}

def wall::prettify($from $[number], $to $[number]) :: {
    $j = 0
    $up = true
    while mem::u8($from + $j) !~ 0 and mem::u8($from + $j) !~ 46 and $j < 38 :: {
        $c = mem::u8($from + $j)
        if $c ~ 45 :: {
            $c = 32
        }
        if $up and $c >= 97 and $c <= 122 :: {
            $c -= 32
        }
        $up = $c ~ 32
        mem::put8($to + $j, $c)
        $j += 1
    }
    mem::put8($to + $j, 0)
}

def wall::consider($name $[number]) :: {
    if not cs::starts($name, cs::z(raw::static(->text:"wallpapers/\u{0}"))) :: {
        return
    }
    if not cs::ends($name, cs::z(raw::static(->text:".png\u{0}"))) or cs::ends($name, cs::z(raw::static(->text:".thumb.png\u{0}"))) :: {
        return
    }
    mem::put64($d_wall_paths + $d_wall_count * 8, $name)
    wall::prettify($name + 11, wall::name($d_wall_count))
    $d_wall_count += 1
}

def wall::scan() :: {
    $d_wall_count = 0
    for $i in 0 to os::module_count() :: {
        if $d_wall_count < 8 :: {
            wall::consider(mem::u64(os::module_at($i)))
        }
    }
}

def wall::thumb($i $[number]) -> $[number] :: {
    if $i < 0 or $i >= $d_wall_count :: {
        return 0
    }
    $slot = $d_wall_thumbs + $i * 8
    if mem::u64($slot) ~ 0 :: {
        $path = mem::u64($d_wall_paths + $i * 8)
        $stem = cs::len($path) - 4
        txt::begin($d_path, 64)
        for $k in 0 to $stem :: {
            txt::char(mem::u8($path + $k))
        }
        txt::add(raw::static(->text:".thumb.png"))
        $module = os::module_find($d_path)
        if $module !~ 0 :: {
            mem::put64($slot, png::decode(mem::u64($module + 8), mem::u64($module + 16)))
        }
    }
    return mem::u64($slot)
}

def wall::set($i $[number]) :: {
    if $i < 0 or $i >= $d_wall_count :: {
        return
    }
    $module = os::module_find(mem::u64($d_wall_paths + $i * 8))
    if $module ~ 0 :: {
        return
    }
    $source = png::decode(mem::u64($module + 8), mem::u64($module + 16))
    if $source ~ 0 :: {
        return
    }
    $fit = img::cover($source, $d_sw, $d_sh)
    img::free($source)
    if $fit ~ 0 :: {
        return
    }
    img::free($d_wall)
    $d_wall = $fit
    $d_wall_index = $i
    ui::damage_all()
}

def desk::next_wallpaper() :: {
    if $d_wall_count > 0 :: {
        wall::set(($d_wall_index + 1) % $d_wall_count)
    }
}

def win::at($i $[number]) -> $[number] :: {
    return $d_wins + $i * 56
}

def win::app($w $[number]) -> $[number] :: {
    return mem::i32($w)
}

def win::x($w $[number]) -> $[number] :: {
    return mem::i32($w + 4)
}

def win::y($w $[number]) -> $[number] :: {
    return mem::i32($w + 8)
}

def win::w($w $[number]) -> $[number] :: {
    return mem::i32($w + 12)
}

def win::h($w $[number]) -> $[number] :: {
    return mem::i32($w + 16)
}

def win::open($w $[number]) -> $[bool] :: {
    return mem::i32($w + 20) !~ 0
}

def win::minimized($w $[number]) -> $[bool] :: {
    return mem::i32($w + 24) !~ 0
}

def win::maximized($w $[number]) -> $[bool] :: {
    return mem::i32($w + 28) !~ 0
}

def win::visible($w $[number]) -> $[bool] :: {
    return win::open($w) and not win::minimized($w)
}

def win::bounds($w $[number], $x $[number], $y $[number], $width $[number], $height $[number]) :: {
    mem::puti($w + 4, $x)
    mem::puti($w + 8, $y)
    mem::puti($w + 12, $width)
    mem::puti($w + 16, $height)
}

def win::rect($w $[number]) -> $[number] :: {
    return box::new(win::x($w), win::y($w), win::w($w), win::h($w))
}

def win::damage($w $[number], $margin $[number]) :: {
    ui::damage(box::inflate(win::rect($w), $margin))
}

def desk::active() -> $[number] :: {
    return mem::i32($d_active)
}

def desk::panel_h() -> $[number] :: {
    $size = mem::i32($d_panel_size)
    if $size ~ 0 :: {
        return 38
    }
    if $size ~ 1 :: {
        return 46
    }
    return 56
}

def desk::panel_top() -> $[bool] :: {
    return mem::i32($d_panel_top) !~ 0
}

def desk::panel_rect() -> $[number] :: {
    $h = desk::panel_h()
    $y = $d_sh - $h
    if desk::panel_top() :: {
        $y = 0
    }
    return box::new(0, $y, $d_sw, $h)
}

def desk::work_area() -> $[number] :: {
    $h = desk::panel_h()
    $y = 0
    if desk::panel_top() :: {
        $y = $h
    }
    return box::new(0, $y, $d_sw, $d_sh - $h)
}

def desk::panel_apply() :: {
    for $i in 0 to 12 :: {
        $w = win::at($i)
        if win::open($w) and win::maximized($w) :: {
            $wa = desk::work_area()
            win::bounds($w, box::x($wa), box::y($wa), box::w($wa), box::h($wa))
        }
    }
    for $i in 0 to 12 :: {
        $w = win::at($i)
        if win::open($w) and not win::maximized($w) :: {
            $wa = desk::work_area()
            $top = box::y($wa)
            $y = calc::max(->a:win::y($w), ->b:$top)
            if $y + win::h($w) > $top + box::h($wa) :: {
                $y = $top + box::h($wa) - win::h($w)
            }
            mem::puti($w + 8, calc::max(->a:$y, ->b:$top))
        }
    }
    ui::damage_all()
}

@unsafe
def desk::find_app($app $[number]) -> $[number] :: {
    $windows $[raw::Block] >> raw::map(->address:$d_wins, ->length:672)
    return fos::wm_find_app($windows, $app)
}

@unsafe
def desk::z_remove($i $[number]) :: {
    $order $[raw::Block] >> raw::map(->address:$d_zorder, ->length:48)
    $count $[raw::Block] >> raw::map(->address:$d_zcount, ->length:4)
    fos::wm_z_remove($order, $count, $i)
}

@unsafe
def desk::stack_raise($i $[number]) :: {
    $order $[raw::Block] >> raw::map(->address:$d_zorder, ->length:48)
    $count $[raw::Block] >> raw::map(->address:$d_zcount, ->length:4)
    $active $[raw::Block] >> raw::map(->address:$d_active, ->length:4)
    $windows $[raw::Block] >> raw::map(->address:$d_wins, ->length:672)
    fos::wm_raise($order, $count, $active, $windows, $i)
}

def desk::raise($i $[number]) :: {
    if $i < 0 or $i >= 12 :: {
        return
    }
    if not win::open(win::at($i)) :: {
        return
    }
    $was = desk::active()
    desk::stack_raise($i)
    win::damage(win::at($i), 40)
    if $was >= 0 and $was !~ $i :: {
        win::damage(win::at($was), 40)
    }
    ui::damage(desk::panel_rect())
    $d_hover_dirty = true
}

@unsafe
def desk::stack_top() :: {
    $order $[raw::Block] >> raw::map(->address:$d_zorder, ->length:48)
    $count $[raw::Block] >> raw::map(->address:$d_zcount, ->length:4)
    $active $[raw::Block] >> raw::map(->address:$d_active, ->length:4)
    $windows $[raw::Block] >> raw::map(->address:$d_wins, ->length:672)
    fos::wm_deactivate_top($order, $count, $active, $windows)
}

def desk::deactivate_to_top() :: {
    desk::stack_top()
    if desk::active() >= 0 :: {
        win::damage(win::at(desk::active()), 40)
    }
    ui::damage(desk::panel_rect())
}

@unsafe
def desk::window_flag($i $[number], $minimize $[bool]) :: {
    $window $[raw::Block] >> raw::map(->address:win::at($i), ->length:56)
    if $minimize :: {
        fos::wm_minimize($window)
    } else :: {
        fos::wm_close($window)
    }
}

def desk::close_window($i $[number]) :: {
    if $i < 0 or $i >= 12 :: {
        return
    }
    if not win::open(win::at($i)) :: {
        return
    }
    win::damage(win::at($i), 40)
    desk::window_flag($i, false)
    ui::begin(16 + $i)
    desk::z_remove($i)
    if desk::active() ~ $i :: {
        desk::deactivate_to_top()
    }
    ui::damage(desk::panel_rect())
    $d_hover_dirty = true
}

def desk::minimize($i $[number]) :: {
    win::damage(win::at($i), 40)
    desk::window_flag($i, true)
    if desk::active() ~ $i :: {
        desk::deactivate_to_top()
    }
    ui::damage(desk::panel_rect())
    $d_hover_dirty = true
}

@unsafe
def desk::wm_toggle($w $[number]) :: {
    box::copy($d_work, desk::work_area())
    $window $[raw::Block] >> raw::map(->address:$w, ->length:56)
    $area $[raw::Block] >> raw::map(->address:$d_work, ->length:16)
    fos::wm_toggle_maximize($window, $area)
}

def desk::toggle_maximize($i $[number]) :: {
    $w = win::at($i)
    win::damage($w, 40)
    desk::wm_toggle($w)
    win::damage($w, 40)
    $d_hover_dirty = true
}

@unsafe
def desk::wm_create($app $[number]) -> $[number] :: {
    box::copy($d_work, desk::work_area())
    $windows $[raw::Block] >> raw::map(->address:$d_wins, ->length:672)
    $area $[raw::Block] >> raw::map(->address:$d_work, ->length:16)
    return fos::wm_create_window($windows, $area, $app, app::def_w($app), app::def_h($app), os::ms())
}

def desk::open_app($app $[number]) :: {
    $d_launcher = false
    $d_ctx = false
    ui::damage_all()
    $old = desk::find_app($app)
    if $old >= 0 :: {
        desk::raise($old)
        return
    }
    $slot = desk::wm_create($app)
    if $slot < 0 :: {
        return
    }
    desk::raise($slot)
}

@unsafe
def desk::wm_next() -> $[number] :: {
    $order $[raw::Block] >> raw::map(->address:$d_zorder, ->length:48)
    $count $[raw::Block] >> raw::map(->address:$d_zcount, ->length:4)
    $windows $[raw::Block] >> raw::map(->address:$d_wins, ->length:672)
    return fos::wm_focus_next($order, $count, $windows)
}

def desk::focus_next() :: {
    $next = desk::wm_next()
    if $next >= 0 :: {
        desk::raise($next)
    }
}

def desk::toast_show() :: {
    $d_toast_until = os::ms() + 7000
    ui::damage_all()
}

def desk::launcher_rect() -> $[number] :: {
    $wa = desk::work_area()
    $h = calc::min(->a:box::h($wa) - 16, ->b:580)
    $y = box::y($wa) + box::h($wa) - 8 - $h
    if desk::panel_top() :: {
        $y = box::y($wa) + 8
    }
    return box::new(8, $y, 500, $h)
}

def desk::ctx_rect() -> $[number] :: {
    $x = $d_ctx_x
    $y = $d_ctx_y
    if $x + 230 > $d_sw - 4 :: {
        $x = $d_sw - 234
    }
    if $y + 176 > $d_sh - 4 :: {
        $y = $d_sh - 180
    }
    return box::new($x, $y, 230, 176)
}

def desk::volume_rect() -> $[number] :: {
    $wa = desk::work_area()
    $y = box::y($wa) + box::h($wa) - 108
    if desk::panel_top() :: {
        $y = box::y($wa) + 8
    }
    return box::new($d_sw - 266, $y, 256, 100)
}

def desk::toast_rect() -> $[number] :: {
    $wa = desk::work_area()
    return box::new($d_sw - 360, box::y($wa) + box::h($wa) - 92, 348, 80)
}

def date::weekday($y $[number], $m $[number], $d $[number]) -> $[number] :: {
    $offsets = cs::z(raw::static(->text:"\u{0}\u{3}\u{2}\u{5}\u{0}\u{3}\u{5}\u{1}\u{4}\u{6}\u{2}\u{4}"))
    if $m < 3 :: {
        $y -= 1
    }
    return ($y + num::div($y, 4) - num::div($y, 100) + num::div($y, 400) + mem::u8($offsets + $m - 1) + $d) % 7
}

def date::strings() :: {
    $h = mem::i32($d_now)
    $minute = mem::i32($d_now + 4)
    txt::begin($d_time, 16)
    if mem::i32($d_clock24) !~ 0 :: {
        txt::pad($h, 2, 48)
        txt::char(58)
        txt::pad($minute, 2, 48)
    } else :: {
        $half = $h % 12
        if $half ~ 0 :: {
            $half = 12
        }
        txt::int($half)
        txt::char(58)
        txt::pad($minute, 2, 48)
        if $h >= 12 :: {
            txt::add(raw::static(->text:" PM"))
        } else :: {
            txt::add(raw::static(->text:" AM"))
        }
    }
    date::date()
}

def date::date() :: {
    $month = mem::i32($d_now + 16)
    if $month < 1 or $month > 12 :: {
        $month = 1
    }
    $day = mem::i32($d_now + 12)
    $days = cs::z(raw::static(->text:"Sun\u{0}Mon\u{0}Tue\u{0}Wed\u{0}Thu\u{0}Fri\u{0}Sat\u{0}"))
    $months = cs::z(raw::static(->text:"Jan\u{0}Feb\u{0}Mar\u{0}Apr\u{0}May\u{0}Jun\u{0}Jul\u{0}Aug\u{0}Sep\u{0}Oct\u{0}Nov\u{0}Dec\u{0}"))
    $weekday = date::weekday(mem::i32($d_now + 20), $month, calc::max(->a:$day, ->b:1))
    txt::begin($d_date, 24)
    txt::str($days + $weekday * 4)
    txt::add(raw::static(->text:", "))
    txt::str($months + ($month - 1) * 4)
    txt::char(32)
    txt::int($day)
}

def draw::wallpaper() :: {
    if $d_wall !~ 0 :: {
        gfx::copy_image($d_wall, 0, 0)
    } else :: {
        gfx::fill(0, 0, $d_sw, $d_sh, col::rgb(32, 80, 120))
    }
}

def desk::icon_app($i $[number]) -> $[number] :: {
    if $i ~ 2 :: {
        return 4
    }
    return $i
}

def desk::icon_rect($i $[number]) -> $[number] :: {
    return box::new(16, 16 + $i * 104, 92, 98)
}

def desk::damage_icons() :: {
    ui::damage(desk::icon_rect(0))
    ui::damage(desk::icon_rect(1))
    ui::damage(desk::icon_rect(2))
}

def draw::desktop_icon($i $[number]) :: {
    $y = 16 + $i * 104
    $hovered = ui::widget($i + 1, desk::icon_rect($i))
    if $d_desktop_sel ~ $i :: {
        gfx::round_border(16, $y, 92, 98, 6, col::with_alpha($d_accent, 90), col::with_alpha($d_accent, 200))
    } else if $hovered :: {
        gfx::round(16, $y, 92, 98, 6, col::argb(40, 255, 255, 255))
    }
    $app = desk::icon_app($i)
    icon::draw(app::icon($app), 38, $y + 8, 48, 0)
    ttf::fit($d_font_ui, 13, app::name($app), 88, $d_text, 32)
    $width = ttf::width($d_font_ui, 13, $d_text)
    gfx::shadow_text($d_font_ui, 13, 16 + num::div(92 - $width, 2), $y + 64, $d_text, 4294967295, col::argb(150, 0, 0, 0))
}

def draw::desktop_icons() :: {
    ui::begin(5)
    for $i in 0 to 3 :: {
        draw::desktop_icon($i)
    }
}

def draw::cross($cx $[number], $cy $[number], $c $[number]) :: {
    gfx::line($cx - 4.5, $cy - 4.5, $cx + 4.5, $cy + 4.5, $c)
    gfx::line($cx + 4.5, $cy - 4.5, $cx - 4.5, $cy + 4.5, $c)
}

def draw::glyph_button($w $[number], $k $[number], $act $[bool]) :: {
    $id = 1 + $k
    $x = win::x($w) + win::w($w) - 100 + $k * 32
    $y = win::y($w) + 5
    $hovered = ui::widget($id, box::new($x, $y, 28, 24))
    if $hovered :: {
        $back = th::button_hover()
        if $id ~ 3 :: {
            $back = col::rgb(218, 68, 83)
        }
        gfx::round($x, $y, 28, 24, 5, $back)
    }
    $c = th::dim()
    if $hovered and $id ~ 3 :: {
        $c = 4294967295
    } else if $act :: {
        $c = th::text()
    }
    $cx = $x + 14
    $cy = $y + 12
    if $id ~ 1 :: {
        gfx::line($cx - 5, $cy + 1.5, $cx + 5, $cy + 1.5, $c)
        gfx::line($cx - 5, $cy + 2, $cx + 5, $cy + 2, $c)
    } else if $id ~ 2 :: {
        if win::maximized($w) :: {
            gfx::round_border($cx - 3, $cy - 5, 8, 8, 1, 0, $c)
            gfx::round_border($cx - 5, $cy - 3, 8, 8, 1, 0, $c)
        } else :: {
            gfx::round_border($cx - 5, $cy - 5, 10, 10, 1, 0, $c)
        }
    } else :: {
        draw::cross($cx, $cy, $c)
    }
}

def draw::title($w $[number], $act $[bool], $r $[number]) :: {
    $x = win::x($w)
    $y = win::y($w)
    $width = win::w($w)
    $back = th::title_off()
    $ink = th::dim()
    if $act :: {
        $back = th::title()
        $ink = th::text()
    }
    gfx::shape($x, $y, $width, 34, $r, $r, 0, 0, $back, 0, 0)
    gfx::fill($x, $y + 33, $width, 1, th::sep())
    $app = win::app($w)
    icon::draw(app::icon($app), $x + 11, $y + 8, 18, 0)
    ttf::fit($d_font_bold, 14, app::name($app), $width - 170, $d_text, 64)
    gfx::text($d_font_bold, 14, $x + 36, $y + num::div(34 - ttf::line($d_font_bold, 14), 2), $d_text, $ink)
}

def draw::content($w $[number]) :: {
    $content = box::new(win::x($w) + 1, win::y($w) + 34, win::w($w) - 2, win::h($w) - 35)
    $saved = gfx::clip()
    gfx::set_clip(box::intersect($saved, $content))
    app::draw(win::app($w), $content)
    gfx::set_clip($saved)
}

def draw::window($i $[number]) :: {
    $w = win::at($i)
    if not win::visible($w) :: {
        return
    }
    $act = $i ~ desk::active()
    $r = 8
    if win::maximized($w) :: {
        $r = 0
    }
    $d_round = $r !~ 0
    ui::begin(16 + $i)
    $x = win::x($w)
    $y = win::y($w)
    $width = win::w($w)
    $height = win::h($w)
    if not win::maximized($w) :: {
        if $act :: {
            gfx::shadow($x, $y, $width, $height, 8, 30, 10, 105)
        } else :: {
            gfx::shadow($x, $y, $width, $height, 8, 20, 5, 60)
        }
    }
    gfx::shape($x, $y, $width, $height, $r, $r, $r, $r, th::window(), 0, 0)
    draw::title($w, $act, $r)
    for $k in 0 to 3 :: {
        draw::glyph_button($w, $k, $act)
    }
    draw::content($w)
    gfx::shape($x, $y, $width, $height, $r, $r, $r, $r, 0, 1, th::sep())
}

def draw::task_button($i $[number], $tx $[number], $py $[number], $ph $[number]) :: {
    $w = win::at($i)
    $y = $py + 4
    $h = $ph - 8
    $b = box::new($tx, $y, 168, $h)
    $hovered = ui::widget(100 + $i, $b)
    $act = $i ~ desk::active() and not win::minimized($w)
    if $act :: {
        $back = col::argb(255, 215, 219, 223)
        if $d_dark :: {
            $back = col::argb(255, 70, 76, 82)
        }
        gfx::round($tx, $y, 168, $h, 6, $back)
    } else if $hovered :: {
        $back = col::argb(255, 228, 231, 234)
        if $d_dark :: {
            $back = col::argb(255, 58, 63, 68)
        }
        gfx::round($tx, $y, 168, $h, 6, $back)
    }
    $app = win::app($w)
    icon::draw(app::icon($app), $tx + 10, $y + num::div($h - 22, 2), 22, 0)
    ttf::fit($d_font_ui, 13, app::name($app), 120, $d_text, 40)
    $ink = th::text()
    if win::minimized($w) :: {
        $ink = th::dim()
    }
    gfx::text($d_font_ui, 13, $tx + 38, ui::text_y($d_font_ui, 13, $b), $d_text, $ink)
    if $act :: {
        gfx::round($tx + 14, $y + $h - 4, 140, 3, 1, $d_accent)
    } else if not win::minimized($w) :: {
        gfx::round($tx + 40, $y + $h - 3, 88, 2, 1, col::with_alpha($d_accent, 140))
    }
}

def draw::tray_icon($id $[number], $x $[number], $y $[number], $name $[number], $lit $[bool]) :: {
    $hovered = ui::widget($id, box::new($x, $y, 30, 30))
    if $hovered or $lit :: {
        gfx::round($x, $y, 30, 30, 6, th::button_hover())
    }
    icon::draw($name, $x + 5, $y + 5, 20, 0)
}

def draw::tray($py $[number], $pw $[number], $ph $[number]) :: {
    $sx = $pw - 10
    $edge = ui::widget(2, box::new($sx, $py, 10, $ph))
    gfx::fill($sx, $py + 4, 1, $ph - 8, th::sep())
    if $edge :: {
        gfx::fill($sx, $py, 10, $ph, col::with_alpha($d_accent, 70))
    }
    date::strings()
    $dw = ttf::width($d_font_ui, 12, $d_date)
    $tw = ttf::width($d_font_bold, 14, $d_time)
    $show = mem::i32($d_show_date) !~ 0
    $cw = $tw
    if $show :: {
        $cw = calc::max(->a:$dw, ->b:$tw)
    }
    $cw += 20
    $cx = $sx - $cw - 4
    $cy = $py + 3
    $ch = $ph - 6
    $cr = box::new($cx, $cy, $cw, $ch)
    if ui::widget(3, $cr) :: {
        gfx::round($cx, $cy, $cw, $ch, 6, th::button_hover())
    }
    if $show :: {
        $top = $cy + num::div($ch - 34, 2)
        gfx::text($d_font_bold, 14, $cx + num::div($cw - $tw, 2), $top, $d_time, th::text())
        gfx::text($d_font_ui, 12, $cx + num::div($cw - $dw, 2), $top + 18, $d_date, th::dim())
    } else :: {
        ui::center($d_font_bold, 14, $cr, $d_time, th::text())
    }
    draw::status_icons($cx, $py + num::div($ph - 30, 2))
}

def draw::status_icons($cx $[number], $y $[number]) :: {
    $name = cs::z(raw::static(->text:"sym-volume\u{0}"))
    if $d_muted :: {
        $name = cs::z(raw::static(->text:"sym-muted\u{0}"))
    }
    draw::tray_icon(4, $cx - 34, $y, $name, $d_volume)
    draw::tray_icon(5, $cx - 68, $y, cs::z(raw::static(->text:"sym-network\u{0}")), false)
}

def draw::panel() :: {
    $p = desk::panel_rect()
    $py = box::y($p)
    $pw = box::w($p)
    $ph = box::h($p)
    ui::begin(1)
    gfx::fill(0, $py, $pw, $ph, th::panel())
    $line = $py
    if desk::panel_top() :: {
        $line = $py + $ph - 1
    }
    gfx::fill(0, $line, $pw, 1, th::sep())
    $pad = num::div($ph - 30, 2)
    $lb = box::new(6, $py + $pad - 1, $ph - 4, $ph - 2 * $pad + 2)
    $hovered = ui::widget(1, $lb)
    $back = $d_accent
    if $d_launcher or $hovered :: {
        $back = col::mix($d_accent, 4294967295, 30)
    }
    gfx::round(6, $py + $pad - 1, $ph - 4, $ph - 2 * $pad + 2, 7, $back)
    ui::center($d_font_bold, 18, $lb, cs::z(raw::static(->text:"F\u{0}")), 4294967295)
    $tx = 6 + $ph - 4 + 10
    for $i in 0 to 12 :: {
        if win::open(win::at($i)) :: {
            draw::task_button($i, $tx, $py, $ph)
            $tx += 172
        }
    }
    draw::tray($py, $pw, $ph)
}

def desk::launcher_filter() -> $[number] :: {
    $n = 0
    for $i in 0 to 6 :: {
        if cs::contains(app::name($i), $d_query) :: {
            mem::puti($d_list + $n * 4, $i)
            $n += 1
        }
    }
    return $n
}

def draw::launcher_header($x $[number], $y $[number]) :: {
    gfx::circle($x + 40, $y + 38, 20, $d_accent)
    ui::center($d_font_bold, 20, box::new($x + 20, $y + 18, 40, 40), cs::z(raw::static(->text:"F\u{0}")), 4294967295)
    gfx::text($d_font_bold, 18, $x + 72, $y + 20, cs::z(raw::static(->text:"FOS Desktop\u{0}")), th::text())
    txt::begin($d_text, 48)
    txt::add(raw::static(->text:"Fabric Operating System "))
    txt::str(app::version())
    gfx::text($d_font_ui, 12, $x + 72, $y + 44, $d_text, th::dim())
}

def draw::launcher_search($x $[number], $y $[number], $w $[number]) :: {
    $sx = $x + 16
    $sy = $y + 72
    $sb = box::new($sx, $sy, $w - 32, 36)
    gfx::round_border($sx, $sy, $w - 32, 36, 7, th::field(), th::sep())
    icon::symbol(raw::static(->text:"sym-search\u{0}"), $sx + 10, $sy + 9, 18)
    $ty = ui::text_y($d_font_ui, 14, $sb)
    if $d_query_len > 0 :: {
        $end = gfx::text($d_font_ui, 14, $sx + 38, $ty, $d_query, th::text())
        if $d_blink :: {
            gfx::fill($end + 1, $sy + 8, 1, 20, th::text())
        }
    } else :: {
        gfx::text($d_font_ui, 14, $sx + 38, $ty, cs::z(raw::static(->text:"Search applications...\u{0}")), th::dim())
        if $d_blink :: {
            gfx::fill($sx + 37, $sy + 8, 1, 20, th::text())
        }
    }
}

def draw::launcher_item($app $[number], $k $[number], $x $[number], $y $[number], $w $[number]) :: {
    $hovered = ui::widget(10 + $app, box::new($x, $y, $w, 54))
    $chosen = $k ~ $d_selection
    if $chosen or $hovered :: {
        $back = th::button_hover()
        if $chosen :: {
            $back = col::with_alpha($d_accent, 60)
        }
        gfx::round($x, $y, $w, 54, 7, $back)
        if $chosen :: {
            gfx::round($x, $y + 10, 3, 34, 1, $d_accent)
        }
    }
    icon::draw(app::icon($app), $x + 12, $y + 9, 36, 0)
    gfx::text($d_font_ui, 15, $x + 62, $y + 8, app::name($app), th::text())
    gfx::text($d_font_ui, 12, $x + 62, $y + 29, app::desc($app), th::dim())
}

def draw::launcher_list($x $[number], $y $[number], $w $[number], $h $[number]) :: {
    $n = desk::launcher_filter()
    if $d_selection >= $n :: {
        $d_selection = calc::max(->a:$n - 1, ->b:0)
    }
    $heading = cs::z(raw::static(->text:"NO MATCHING APPLICATIONS\u{0}"))
    if $n > 0 :: {
        $heading = cs::z(raw::static(->text:"APPLICATIONS\u{0}"))
    }
    gfx::text($d_font_bold, 12, $x + 20, $y + 122, $heading, th::dim())
    for $k in 0 to $n :: {
        $top = $y + 144 + $k * 58
        if $top + 56 <= $y + $h - 62 :: {
            draw::launcher_item(mem::i32($d_list + $k * 4), $k, $x + 10, $top, $w - 20)
        }
    }
}

def draw::power_button($id $[number], $x $[number], $y $[number], $w $[number], $icon $[number], $label $[number]) :: {
    $r = box::new($x, $y, $w, 34)
    if ui::widget($id, $r) :: {
        gfx::round($x, $y, $w, 34, 6, th::button_hover())
    }
    icon::draw($icon, $x + 8, $y + 8, 18, 0)
    gfx::text($d_font_ui, 14, $x + 34, ui::text_y($d_font_ui, 14, $r), $label, th::text())
}

def draw::launcher() :: {
    $r = desk::launcher_rect()
    $x = box::x($r)
    $y = box::y($r)
    $w = box::w($r)
    $h = box::h($r)
    ui::begin(2)
    gfx::shadow($x, $y, $w, $h, 10, 26, 8, 110)
    gfx::round_border($x, $y, $w, $h, 10, th::popup(), th::sep())
    draw::launcher_header($x, $y)
    draw::launcher_search($x, $y, $w)
    draw::launcher_list($x, $y, $w, $h)
    $fy = $y + $h - 56
    gfx::fill($x + 1, $fy, $w - 2, 1, th::sep())
    draw::power_button(50, $x + 16, $fy + 11, 128, cs::z(raw::static(->text:"sym-shutdown\u{0}")), cs::z(raw::static(->text:"Shut Down\u{0}")))
    draw::power_button(51, $x + 152, $fy + 11, 112, cs::z(raw::static(->text:"sym-reboot\u{0}")), cs::z(raw::static(->text:"Restart\u{0}")))
}

def desk::ctx_label($i $[number]) -> $[number] :: {
    if $i ~ 0 :: {
        return cs::z(raw::static(->text:"Open Terminal\u{0}"))
    }
    if $i ~ 1 :: {
        return cs::z(raw::static(->text:"Open Files\u{0}"))
    }
    if $i ~ 2 :: {
        return cs::z(raw::static(->text:"System Settings\u{0}"))
    }
    if $i ~ 4 :: {
        return cs::z(raw::static(->text:"Next Wallpaper\u{0}"))
    }
    if $d_dark :: {
        return cs::z(raw::static(->text:"Switch to Light Theme\u{0}"))
    }
    return cs::z(raw::static(->text:"Switch to Dark Theme\u{0}"))
}

def draw::ctx_item($i $[number], $x $[number], $y $[number], $w $[number]) :: {
    $r = box::new($x, $y, $w, 30)
    if ui::widget($i + 1, $r) :: {
        gfx::round($x, $y, $w, 30, 5, col::with_alpha($d_accent, 70))
    }
    gfx::text($d_font_ui, 14, $x + 14, ui::text_y($d_font_ui, 14, $r), desk::ctx_label($i), th::text())
}

def draw::ctx() :: {
    $r = desk::ctx_rect()
    $x = box::x($r)
    $y = box::y($r)
    $w = box::w($r)
    $h = box::h($r)
    ui::begin(3)
    gfx::shadow($x, $y, $w, $h, 8, 20, 6, 100)
    gfx::round_border($x, $y, $w, $h, 8, th::popup(), th::sep())
    $row = $y + 8
    for $i in 0 to 6 :: {
        if $i ~ 3 :: {
            gfx::fill($x + 10, $row + 4, $w - 20, 1, th::sep())
            $row += 10
        } else :: {
            draw::ctx_item($i, $x + 6, $row, $w - 12)
            $row += 30
        }
    }
}

def draw::volume() :: {
    $r = desk::volume_rect()
    $x = box::x($r)
    $y = box::y($r)
    $w = box::w($r)
    ui::begin(4)
    gfx::shadow($x, $y, $w, 100, 10, 22, 6, 100)
    gfx::round_border($x, $y, $w, 100, 10, th::popup(), th::sep())
    gfx::text($d_font_bold, 14, $x + 16, $y + 12, cs::z(raw::static(->text:"Volume\u{0}")), th::text())
    $level = $d_level
    if $d_muted :: {
        $level = 0
    }
    txt::begin($d_text, 8)
    txt::int($level)
    txt::char(37)
    gfx::text($d_font_ui, 13, $x + $w - 16 - ttf::width($d_font_ui, 13, $d_text), $y + 13, $d_text, th::dim())
    $tx = $x + 16
    $ty = $y + 46
    $tw = $w - 32
    ui::widget(1, box::new($tx - 4, $ty - 10, $tw + 8, 26))
    gfx::round($tx, $ty, $tw, 6, 3, th::sep())
    $fill = num::div($level * $tw, 100)
    if $fill > 0 :: {
        gfx::round($tx, $ty, $fill, 6, 3, $d_accent)
    }
    gfx::circle($tx + $fill, $ty + 3, 8, $d_accent)
    gfx::circle($tx + $fill, $ty + 3, 5, th::popup())
    $label = cs::z(raw::static(->text:"Mute\u{0}"))
    if $d_muted :: {
        $label = cs::z(raw::static(->text:"Unmute\u{0}"))
    }
    ui::button(2, box::new($x + 16, $y + 66, 100, 26), $label, false)
    gfx::text($d_font_ui, 11, $x + 124, $y + 71, cs::z(raw::static(->text:"No audio device\u{0}")), th::dim())
}

def draw::toast() :: {
    if $d_toast_until ~ 0 :: {
        return
    }
    $r = desk::toast_rect()
    $x = box::x($r)
    $y = box::y($r)
    $w = box::w($r)
    ui::begin(6)
    ui::widget(1, $r)
    gfx::shadow($x, $y, $w, 80, 10, 22, 6, 110)
    gfx::round_border($x, $y, $w, 80, 10, th::popup(), th::sep())
    gfx::round($x + 1, $y + 14, 3, 52, 1, $d_accent)
    $info = icon::get(cs::z(raw::static(->text:"sym-info\u{0}")), 32)
    if $info !~ 0 :: {
        gfx::image($info, $x + 16, $y + 20)
    }
    gfx::text($d_font_bold, 14, $x + 62, $y + 14, $d_toast_title, th::text())
    ttf::fit($d_font_ui, 13, $d_toast_body, $w - 80, $d_text, 96)
    gfx::text($d_font_ui, 13, $x + 62, $y + 40, $d_text, th::dim())
}

def desk::snap_rect() -> $[number] :: {
    $wa = desk::work_area()
    $x = box::x($wa)
    $y = box::y($wa)
    $w = box::w($wa)
    $h = box::h($wa)
    if $d_snap ~ 1 :: {
        return box::new($x + 6, $y + 6, $w - 12, $h - 12)
    }
    if $d_snap ~ 2 :: {
        return box::new($x + 6, $y + 6, num::div($w, 2) - 9, $h - 12)
    }
    return box::new($x + num::div($w, 2) + 3, $y + 6, num::div($w, 2) - 9, $h - 12)
}

def draw::stack($dmg $[number]) :: {
    for $j in 0 to mem::i32($d_zcount) :: {
        $i = mem::i32($d_zorder + $j * 4)
        $w = win::at($i)
        if win::visible($w) :: {
            if not box::empty(box::intersect(box::inflate(win::rect($w), 44), $dmg)) :: {
                draw::window($i)
            }
        }
    }
}

def draw::compose($dmg $[number]) :: {
    gfx::set_clip($dmg)
    draw::wallpaper()
    draw::desktop_icons()
    draw::stack($dmg)
    gfx::set_clip($dmg)
    if $d_snap !~ 0 :: {
        $s = desk::snap_rect()
        gfx::round_border(box::x($s), box::y($s), box::w($s), box::h($s), 10, col::with_alpha($d_accent, 70), col::with_alpha($d_accent, 220))
    }
    draw::panel()
    if $d_launcher :: {
        draw::launcher()
    }
    if $d_volume :: {
        draw::volume()
    }
    draw::toast()
    if $d_ctx :: {
        draw::ctx()
    }
}

@unsafe
def desk::window_at($x $[number], $y $[number]) -> $[number] :: {
    $order $[raw::Block] >> raw::map(->address:$d_zorder, ->length:48)
    $count $[raw::Block] >> raw::map(->address:$d_zcount, ->length:4)
    $windows $[raw::Block] >> raw::map(->address:$d_wins, ->length:672)
    return fos::wm_window_at($order, $count, $windows, $x, $y)
}

def desk::container_at($x $[number], $y $[number]) -> $[number] :: {
    if $d_ctx and box::hit(desk::ctx_rect(), $x, $y) :: {
        return 3
    }
    if $d_launcher and box::hit(desk::launcher_rect(), $x, $y) :: {
        return 2
    }
    if $d_volume and box::hit(desk::volume_rect(), $x, $y) :: {
        return 4
    }
    if $d_toast_until !~ 0 and box::hit(desk::toast_rect(), $x, $y) :: {
        return 6
    }
    if box::hit(desk::panel_rect(), $x, $y) :: {
        return 1
    }
    $i = desk::window_at($x, $y)
    if $i >= 0 :: {
        return 16 + $i
    }
    return 5
}

@unsafe
def desk::find_widget($x $[number], $y $[number]) -> $[bool] :: {
    $owner = desk::container_at($x, $y)
    $widgets $[raw::Block] >> raw::map(->address:$d_widgets, ->length:9216)
    $count $[raw::Block] >> raw::map(->address:$d_widget_count, ->length:4)
    $output $[raw::Block] >> raw::map(->address:$d_found, ->length:24)
    return fos::ui_find_widget($widgets, $count, $owner, $x, $y, $output) ~ 1
}

def desk::update_hover() :: {
    $d_hover_dirty = false
    $found = desk::find_widget($d_mouse_x, $d_mouse_y)
    $owner = 0
    $id = 0
    if $found :: {
        $owner = mem::i32($d_found)
        $id = mem::i32($d_found + 4)
    }
    if $owner ~ $d_hover_owner and $id ~ $d_hover_id :: {
        return
    }
    ui::damage(box::inflate($d_hover_rect, 2))
    $d_hover_owner = $owner
    $d_hover_id = $id
    if $found :: {
        box::copy($d_hover_rect, $d_found + 8)
    } else :: {
        box::set($d_hover_rect, 0, 0, 0, 0)
    }
    ui::damage(box::inflate($d_hover_rect, 2))
}

def desk::close_popups() :: {
    if $d_launcher :: {
        $d_launcher = false
        ui::damage(box::inflate(desk::launcher_rect(), 4))
    }
    if $d_volume :: {
        $d_volume = false
        ui::damage(box::inflate(desk::volume_rect(), 4))
    }
    if $d_ctx :: {
        $d_ctx = false
        ui::damage(box::inflate(desk::ctx_rect(), 4))
    }
    $d_hover_dirty = true
}

def desk::launcher_toggle() :: {
    if $d_launcher :: {
        desk::close_popups()
        return
    }
    desk::close_popups()
    $d_launcher = true
    mem::put8($d_query, 0)
    $d_query_len = 0
    $d_selection = 0
    ui::damage(box::inflate(desk::launcher_rect(), 4))
    $d_hover_dirty = true
}

def desk::launch($k $[number]) :: {
    $n = desk::launcher_filter()
    if $k < 0 or $k >= $n :: {
        return
    }
    $app = mem::i32($d_list + $k * 4)
    desk::close_popups()
    desk::open_app($app)
}

def desk::volume_from_mouse() :: {
    $r = desk::volume_rect()
    $v = num::div(($d_mouse_x - (box::x($r) + 16)) * 100, box::w($r) - 32)
    $d_level = calc::min(->a:calc::max(->a:$v, ->b:0), ->b:100)
    $d_muted = false
    ui::damage(box::inflate($r, 2))
    ui::damage(desk::panel_rect())
}

def click::show_desktop() :: {
    $any = false
    for $i in 0 to 12 :: {
        if win::visible(win::at($i)) :: {
            $any = true
        }
    }
    $flag = 0
    if $any :: {
        $flag = 1
    }
    for $i in 0 to 12 :: {
        if win::open(win::at($i)) :: {
            mem::puti(win::at($i) + 24, $flag)
        }
    }
    if $any :: {
        mem::puti($d_active, -1)
    } else :: {
        desk::deactivate_to_top()
    }
    ui::damage_all()
}

def click::panel($id $[number]) :: {
    if $id ~ 1 :: {
        desk::launcher_toggle()
    } else if $id ~ 2 :: {
        click::show_desktop()
    } else if $id ~ 3 :: {
        desk::open_app(4)
    } else if $id ~ 4 :: {
        desk::close_popups()
        $d_volume = true
        ui::damage(box::inflate(desk::volume_rect(), 4))
        $d_hover_dirty = true
    } else if $id ~ 5 :: {
        txt::begin($d_toast_title, 48)
        txt::add(raw::static(->text:"Network"))
        txt::begin($d_toast_body, 96)
        txt::add(raw::static(->text:"No network adapter driver is available yet."))
        desk::toast_show()
    } else if $id >= 100 and $id < 112 :: {
        $i = $id - 100
        if $i ~ desk::active() and not win::minimized(win::at($i)) :: {
            desk::minimize($i)
        } else :: {
            desk::raise($i)
        }
    }
}

def click::launcher($id $[number]) :: {
    if $id >= 10 and $id < 16 :: {
        $n = desk::launcher_filter()
        $choice = -1
        for $k in 0 to $n :: {
            if mem::i32($d_list + $k * 4) ~ $id - 10 :: {
                $choice = $k
            }
        }
        desk::launch($choice)
    } else if $id ~ 50 :: {
        os::poweroff()
    } else if $id ~ 51 :: {
        os::reboot()
    }
}

def click::ctx($id $[number]) :: {
    desk::close_popups()
    if $id ~ 1 :: {
        desk::open_app(0)
    } else if $id ~ 2 :: {
        desk::open_app(1)
    } else if $id ~ 3 :: {
        desk::open_app(4)
    } else if $id ~ 5 :: {
        desk::next_wallpaper()
    } else if $id ~ 6 :: {
        desk::theme_apply(not $d_dark)
    }
}

def click::volume($id $[number]) :: {
    if $id ~ 1 :: {
        desk::volume_from_mouse()
    } else if $id ~ 2 :: {
        $d_muted = not $d_muted
        ui::damage(box::inflate(desk::volume_rect(), 2))
        ui::damage(desk::panel_rect())
    }
}

def click::desktop($id $[number], $double $[bool]) :: {
    $i = $id - 1
    if $d_desktop_sel !~ $i :: {
        $d_desktop_sel = $i
        desk::damage_icons()
    }
    if $double :: {
        desk::open_app(desk::icon_app($i))
    }
}

def click::window($i $[number], $id $[number]) :: {
    if $id ~ 1 :: {
        desk::minimize($i)
    } else if $id ~ 2 :: {
        desk::toggle_maximize($i)
    } else if $id ~ 3 :: {
        desk::close_window($i)
    } else if app::has_widget(win::app(win::at($i))) :: {
        app::widget(win::app(win::at($i)), $id)
        win::damage(win::at($i), 0)
    }
}

def click::owner($owner $[number], $id $[number], $double $[bool]) :: {
    if $owner ~ 1 :: {
        click::panel($id)
    } else if $owner ~ 2 :: {
        click::launcher($id)
    } else if $owner ~ 3 :: {
        click::ctx($id)
    } else if $owner ~ 4 :: {
        click::volume($id)
    } else if $owner ~ 6 :: {
        $d_toast_until = 0
        ui::damage(box::inflate(desk::toast_rect(), 24))
    } else if $owner ~ 5 :: {
        click::desktop($id, $double)
    } else if $owner >= 16 :: {
        click::window($owner - 16, $id)
    }
}

@unsafe
def desk::resize_zone($w $[number], $x $[number], $y $[number]) -> $[number] :: {
    $window $[raw::Block] >> raw::map(->address:$w, ->length:56)
    return fos::wm_resize_zone($window, $x, $y)
}

def desk::remember($moment $[number], $owner $[number], $id $[number]) :: {
    $d_last_ms = $moment
    $d_last_owner = $owner
    $d_last_id = $id
}

def desk::press_frame($i $[number], $x $[number], $y $[number], $moment $[number]) -> $[bool] :: {
    $w = win::at($i)
    $zone = desk::resize_zone($w, $x, $y)
    if $zone !~ 0 :: {
        $d_resize = $i
        $d_zone = $zone
        $d_ox = win::x($w)
        $d_oy = win::y($w)
        $d_ow = win::w($w)
        $d_oh = win::h($w)
        $d_rx = $x
        $d_ry = $y
        return false
    }
    if $y < win::y($w) or $y >= win::y($w) + 34 or $x < win::x($w) or $x >= win::x($w) + win::w($w) :: {
        return false
    }
    if $moment - $d_last_ms < 450 and $d_last_owner ~ 16 + $i and $d_last_id ~ -1 :: {
        desk::toggle_maximize($i)
        $d_last_ms = 0
        return true
    }
    $d_drag = $i
    $d_drag_x = $x - win::x($w)
    $d_drag_y = $y - win::y($w)
    $d_drag_max = win::maximized($w)
    $d_press_x = $x
    $d_press_y = $y
    desk::remember($moment, 16 + $i, -1)
    return true
}

def desk::press_background() :: {
    if $d_desktop_sel >= 0 :: {
        $d_desktop_sel = -1
        desk::damage_icons()
    }
    $was = desk::active()
    mem::puti($d_active, -1)
    if $was >= 0 :: {
        win::damage(win::at($was), 40)
    }
    ui::damage(desk::panel_rect())
}

def desk::dismiss($owner $[number], $button_owner $[number], $button_id $[number], $toggle $[number]) -> $[bool] :: {
    $on_button = $owner ~ 1 and $button_owner ~ 1 and $button_id ~ $toggle
    desk::close_popups()
    return $on_button
}

def desk::mouse_press($x $[number], $y $[number]) :: {
    $moment = os::ms()
    $owner = desk::container_at($x, $y)
    $found = desk::find_widget($x, $y)
    $wd_owner = 0
    $wd_id = 0
    if $found :: {
        $wd_owner = mem::i32($d_found)
        $wd_id = mem::i32($d_found + 4)
    }
    if $d_ctx and $owner !~ 3 :: {
        desk::close_popups()
        return
    }
    if $d_launcher and $owner !~ 2 :: {
        if desk::dismiss($owner, $wd_owner, $wd_id, 1) :: {
            return
        }
    }
    if $d_volume and $owner !~ 4 :: {
        if desk::dismiss($owner, $wd_owner, $wd_id, 4) :: {
            return
        }
    }
    $dx = $x - $d_last_x
    $dy = $y - $d_last_y
    $double = $found and $moment - $d_last_ms < 450 and $wd_owner ~ $d_last_owner and $wd_id ~ $d_last_id and $dx * $dx + $dy * $dy < 64
    if $owner >= 16 :: {
        desk::raise($owner - 16)
        if $found and $wd_owner ~ $owner :: {
            click::owner($owner, $wd_id, false)
        } else if desk::press_frame($owner - 16, $x, $y, $moment) :: {
            return
        }
    } else if $found :: {
        click::owner($owner, $wd_id, $double)
    } else if $owner ~ 5 :: {
        desk::press_background()
    }
    if $found :: {
        desk::remember($moment, $wd_owner, $wd_id)
    } else :: {
        desk::remember($moment, $owner, 0)
    }
    $d_last_x = $x
    $d_last_y = $y
    $d_hover_dirty = true
}

def desk::mouse_context($x $[number], $y $[number]) :: {
    $owner = desk::container_at($x, $y)
    desk::close_popups()
    if $owner !~ 5 :: {
        return
    }
    $d_ctx = true
    $d_ctx_x = $x
    $d_ctx_y = $y
    ui::damage(box::inflate(desk::ctx_rect(), 4))
    $d_hover_dirty = true
}

def desk::apply_snap($i $[number]) :: {
    $w = win::at($i)
    $wa = desk::work_area()
    $x = box::x($wa)
    $y = box::y($wa)
    $width = box::w($wa)
    $height = box::h($wa)
    win::damage($w, 40)
    if $d_snap ~ 1 :: {
        if not win::maximized($w) :: {
            desk::toggle_maximize($i)
        }
    } else :: {
        if not win::maximized($w) :: {
            mem::copy($w + 32, $w + 4, 16)
        }
        mem::puti($w + 28, 0)
        if $d_snap ~ 2 :: {
            win::bounds($w, $x, $y, num::div($width, 2), $height)
        } else :: {
            win::bounds($w, $x + num::div($width, 2), $y, $width - num::div($width, 2), $height)
        }
    }
    win::damage($w, 40)
}

def desk::restore_for_drag($w $[number]) -> $[bool] :: {
    $dx = $d_mouse_x - $d_press_x
    $dy = $d_mouse_y - $d_press_y
    if $dx * $dx + $dy * $dy < 25 :: {
        return false
    }
    $ratio = num::div(($d_press_x - win::x($w)) * 1000, calc::max(->a:win::w($w), ->b:1))
    $width = mem::i32($w + 40)
    $height = mem::i32($w + 44)
    $x = $d_mouse_x - num::div($width * $ratio, 1000)
    win::bounds($w, $x, $d_mouse_y - 16, $width, $height)
    mem::puti($w + 28, 0)
    $d_drag_x = $d_mouse_x - $x
    $d_drag_y = 16
    $d_drag_max = false
    return true
}

@unsafe
def desk::wm_drag($w $[number]) :: {
    $wa = desk::work_area()
    mem::puti($d_args, $d_mouse_x)
    mem::puti($d_args + 4, $d_mouse_y)
    mem::puti($d_args + 8, $d_drag_x)
    mem::puti($d_args + 12, $d_drag_y)
    mem::puti($d_args + 16, box::y($wa))
    mem::puti($d_args + 20, box::h($wa))
    $window $[raw::Block] >> raw::map(->address:$w, ->length:56)
    $arguments $[raw::Block] >> raw::map(->address:$d_args, ->length:24)
    fos::wm_drag($window, $arguments)
}

def desk::drag_motion() :: {
    $w = win::at($d_drag)
    $old = box::inflate(win::rect($w), 40)
    if $d_drag_max :: {
        if not desk::restore_for_drag($w) :: {
            return
        }
    } else :: {
        desk::wm_drag($w)
    }
    $previous = $d_snap
    $d_snap = 0
    if $d_mouse_y <= 1 :: {
        $d_snap = 1
    } else if $d_mouse_x <= 1 :: {
        $d_snap = 2
    } else if $d_mouse_x >= $d_sw - 2 :: {
        $d_snap = 3
    }
    if $d_snap !~ $previous :: {
        ui::damage_all()
    }
    ui::damage($old)
    win::damage($w, 40)
}

@unsafe
def desk::wm_resize($w $[number]) :: {
    $app = win::app($w)
    mem::puti($d_args, $d_ox)
    mem::puti($d_args + 4, $d_oy)
    mem::puti($d_args + 8, $d_ow)
    mem::puti($d_args + 12, $d_oh)
    mem::puti($d_args + 16, $d_mouse_x - $d_rx)
    mem::puti($d_args + 20, $d_mouse_y - $d_ry)
    mem::puti($d_args + 24, $d_zone)
    mem::puti($d_args + 28, app::min_w($app))
    mem::puti($d_args + 32, app::min_h($app))
    $window $[raw::Block] >> raw::map(->address:$w, ->length:56)
    $arguments $[raw::Block] >> raw::map(->address:$d_args, ->length:36)
    fos::wm_resize($window, $arguments)
}

def desk::mouse_motion($buttons $[number]) :: {
    $left = $buttons % 2 ~ 1
    if $d_drag >= 0 and $left :: {
        desk::drag_motion()
    } else if $d_resize >= 0 and $left :: {
        $w = win::at($d_resize)
        win::damage($w, 40)
        desk::wm_resize($w)
        win::damage($w, 40)
    } else if not $d_launcher and $d_volume and $left :: {
        if desk::find_widget($d_mouse_x, $d_mouse_y) :: {
            if mem::i32($d_found) ~ 4 and mem::i32($d_found + 4) ~ 1 :: {
                desk::volume_from_mouse()
            }
        }
    }
}

def desk::mouse_event($x $[number], $y $[number], $buttons $[number]) :: {
    $ox = $d_mouse_x
    $oy = $d_mouse_y
    $d_mouse_x = calc::min(->a:calc::max(->a:$x, ->b:0), ->b:$d_sw - 1)
    $d_mouse_y = calc::min(->a:calc::max(->a:$y, ->b:0), ->b:$d_sh - 1)
    $left = $buttons % 2 ~ 1
    $was_left = $d_buttons % 2 ~ 1
    if raw::bit_and(->a:$buttons, ->b:2) !~ 0 and raw::bit_and(->a:$d_buttons, ->b:2) ~ 0 :: {
        desk::mouse_context($d_mouse_x, $d_mouse_y)
    }
    if $left and not $was_left :: {
        desk::mouse_press($d_mouse_x, $d_mouse_y)
    }
    if $ox !~ $d_mouse_x or $oy !~ $d_mouse_y :: {
        desk::mouse_motion($buttons)
        if $d_drag < 0 and $d_resize < 0 :: {
            $d_hover_dirty = true
        }
    }
    if $was_left and not $left :: {
        if $d_drag >= 0 and $d_snap !~ 0 :: {
            desk::apply_snap($d_drag)
            $d_snap = 0
            ui::damage_all()
        }
        $d_drag = -1
        $d_resize = -1
        $d_snap = 0
        $d_hover_dirty = true
    }
    $d_buttons = $buttons
}

@unsafe
def desk::packet($value $[number]) -> $[number] :: {
    $state $[raw::Block] >> raw::map(->address:$d_mouse_state, ->length:16)
    return fos::mouse_packet_step($state, $value)
}

def desk::signed_byte($v $[number]) -> $[number] :: {
    if $v >= 128 :: {
        return $v - 256
    }
    return $v
}

def desk::poll_mouse() :: {
    $value = os::mouse()
    while $value >= 0 :: {
        $packed = desk::packet($value % 256)
        if $packed >= 2147483648 :: {
            $bits = $packed - 2147483648
            $dx = desk::signed_byte($bits % 256)
            $dy = desk::signed_byte(calc::floor(->value:$bits / 256) % 256)
            desk::mouse_event($d_mouse_x + $dx, $d_mouse_y + $dy, calc::floor(->value:$bits / 65536) % 8)
        }
        $value = os::mouse()
    }
}

def desk::launcher_key($key $[number]) :: {
    $n = desk::launcher_filter()
    if $key ~ 27 :: {
        desk::close_popups()
        return
    }
    if $key ~ 10 :: {
        desk::launch($d_selection)
        return
    }
    if $key ~ 256 :: {
        if $d_selection > 0 :: {
            $d_selection -= 1
        }
    } else if $key ~ 257 :: {
        if $d_selection + 1 < $n :: {
            $d_selection += 1
        }
    } else if $key ~ 8 :: {
        if $d_query_len > 0 :: {
            $d_query_len -= 1
            mem::put8($d_query + $d_query_len, 0)
        }
        $d_selection = 0
    } else if $key >= 32 and $key < 127 and $d_query_len < 40 :: {
        mem::put8($d_query + $d_query_len, $key)
        $d_query_len += 1
        mem::put8($d_query + $d_query_len, 0)
        $d_selection = 0
    }
    ui::damage(box::inflate(desk::launcher_rect(), 2))
}

def desk::handle_key($key $[number], $code $[number]) :: {
    $super = $code ~ 91 or $code ~ 92
    $special = $super or ($d_alt and ($code ~ 15 or $code ~ 62)) or ($d_ctrl and $d_alt and $code ~ 20)
    if $key ~ 0 and not $special :: {
        return
    }
    if $super :: {
        desk::launcher_toggle()
    } else if $d_alt and $code ~ 15 :: {
        desk::focus_next()
    } else if $d_alt and $code ~ 62 :: {
        if desk::active() >= 0 :: {
            desk::close_window(desk::active())
        }
    } else if $d_ctrl and $d_alt and $code ~ 20 :: {
        desk::open_app(0)
    } else if $d_launcher :: {
        desk::launcher_key($key)
    } else if $key ~ 27 :: {
        desk::close_popups()
    } else if desk::active() >= 0 :: {
        desk::app_key($key)
    }
}

def desk::app_key($key $[number]) :: {
    $w = win::at(desk::active())
    if app::has_key(win::app($w)) :: {
        app::key(win::app($w), $key)
        win::damage(win::at(desk::active()), 0)
    }
}

def desk::extended_key($code $[number]) -> $[number] :: {
    if $code ~ 72 :: {
        return 256
    }
    if $code ~ 80 :: {
        return 257
    }
    if $code ~ 75 :: {
        return 258
    }
    if $code ~ 77 :: {
        return 259
    }
    if $code ~ 71 :: {
        return 260
    }
    if $code ~ 79 :: {
        return 261
    }
    if $code ~ 83 :: {
        return 262
    }
    if $code ~ 73 :: {
        return 263
    }
    if $code ~ 81 :: {
        return 264
    }
    if $code ~ 53 :: {
        return 47
    }
    if $code ~ 28 :: {
        return 10
    }
    return 0
}

def desk::scancode($byte $[number]) :: {
    if $byte ~ 224 :: {
        $d_e0 = true
        return
    }
    $extended = $d_e0
    $d_e0 = false
    $release = $byte >= 128
    $code = $byte % 128
    if $code ~ 42 or $code ~ 54 :: {
        $d_shift = not $release
        return
    }
    if $code ~ 29 :: {
        $d_ctrl = not $release
        return
    }
    if $code ~ 56 :: {
        $d_alt = not $release
        return
    }
    if $release :: {
        return
    }
    if $code ~ 58 and not $extended :: {
        $d_caps = not $d_caps
        return
    }
    desk::press_key($code, $extended)
}

def desk::flag($value $[bool]) -> $[number] :: {
    if $value :: {
        return 1
    }
    return 0
}

def desk::press_key($code $[number], $extended $[bool]) :: {
    if $extended :: {
        desk::handle_key(desk::extended_key($code), $code)
        return
    }
    $key = fos::scancode_to_key($code, desk::flag($d_shift), desk::flag($d_caps))
    $passed = $code
    if $code ~ 91 :: {
        $passed = 0
    }
    desk::handle_key($key, $passed)
}

def desk::poll_keyboard() :: {
    $value = os::key()
    while $value >= 0 :: {
        desk::scancode($value % 256)
        $value = os::key()
    }
}

def desk::fatal_line($line $[number], $y $[number]) :: {
    gfx::fallback_text($gfx_px, $gfx_w, 24, $y, $line, col::rgb(239, 240, 241))
}

def desk::fatal($message $[number]) :: {
    if $gfx_px ~ 0 :: {
        desk::screen_size()
        gfx::init($d_sw, $d_sh)
    }
    gfx::set_clip(box::new(0, 0, $gfx_w, $gfx_h))
    gfx::fill(0, 0, $gfx_w, $gfx_h, col::rgb(27, 30, 32))
    gfx::fallback_text($gfx_px, $gfx_w, 24, 24, cs::z(raw::static(->text:"FOS DESKTOP CANNOT START\u{0}")), col::rgb(218, 68, 83))
    $y = 64
    $p = 0
    while mem::u8($message + $p) !~ 0 and $y + 16 < $gfx_h :: {
        $n = 0
        while mem::u8($message + $p + $n) !~ 0 and mem::u8($message + $p + $n) !~ 10 and $n < 96 :: {
            mem::put8($d_text + $n, mem::u8($message + $p + $n))
            $n += 1
        }
        mem::put8($d_text + $n, 0)
        desk::fatal_line($d_text, $y)
        $y += 20
        $p += $n
        if mem::u8($message + $p) ~ 10 :: {
            $p += 1
        }
    }
    gfx::present(box::new(0, 0, $gfx_w, $gfx_h), 0, 0, 0)
    while true :: {
        os::idle()
    }
}

def desk::screen_size() :: {
    os::display_size($d_args, $d_args + 4)
    $d_sw = mem::i32($d_args)
    $d_sh = mem::i32($d_args + 4)
}

def desk::load_font($name $[raw::Block]) -> $[number] :: {
    $module = os::module_find(cs::z($name))
    if $module ~ 0 :: {
        return 0
    }
    return ttf::load(mem::u64($module + 8), mem::u64($module + 16))
}

def desk::timers($moment $[number]) :: {
    if $moment - $d_rtc_at >= 500 or $d_rtc_at ~ 0 :: {
        $d_rtc_at = calc::max(->a:$moment, ->b:1)
        os::rtc($d_now)
    }
    if mem::i32($d_now + 4) !~ $d_minute :: {
        $d_minute = mem::i32($d_now + 4)
        ui::damage(desk::panel_rect())
    }
    if $d_toast_until !~ 0 and $moment > $d_toast_until :: {
        $d_toast_until = 0
        ui::damage(box::inflate(desk::toast_rect(), 24))
    }
    if $moment - $d_blink_at >= 500 :: {
        $d_blink_at = $moment
        $d_blink = not $d_blink
        if $d_launcher :: {
            ui::damage(box::inflate(desk::launcher_rect(), 2))
        }
        $t = desk::find_app(0)
        if $t >= 0 and $t ~ desk::active() :: {
            if not win::minimized(win::at($t)) :: {
                win::damage(win::at($t), 0)
            }
        }
    }
    if $moment - $d_second >= 1000 :: {
        $d_second = $moment
        $m = desk::find_app(2)
        if $m >= 0 :: {
            if not win::minimized(win::at($m)) :: {
                win::damage(win::at($m), 0)
            }
        }
    }
}

def desk::cursor($cx $[number], $cy $[number], $old_x $[number], $old_y $[number]) :: {
    if $d_cursor ~ 0 or ($cx ~ $old_x and $cy ~ $old_y) :: {
        return
    }
    $w = mem::i32($d_cursor)
    $h = mem::i32($d_cursor + 4)
    gfx::present(box::new($old_x, $old_y, $w, $h), $d_cursor, $cx, $cy)
    gfx::cursor_overlay(box::new($cx, $cy, $w, $h), $d_cursor, $cx, $cy)
}

def desk::redraw($cx $[number], $cy $[number], $old_x $[number], $old_y $[number]) :: {
    box::copy($d_frame, $d_damage)
    box::set($d_damage, 0, 0, 0, 0)
    $start = os::ms()
    draw::compose($d_frame)
    gfx::set_clip(box::new(0, 0, $d_sw, $d_sh))
    gfx::present($d_frame, $d_cursor, $cx, $cy)
    desk::cursor($cx, $cy, $old_x, $old_y)
    mem::put32($d_history + $d_history_head * 4, os::ms() - $start)
    $d_history_head = ($d_history_head + 1) % 120
}

def desk::fonts() :: {
    $d_font_ui = desk::load_font(raw::static(->text:"fonts/NotoSans-Regular.ttf\u{0}"))
    $d_font_bold = desk::load_font(raw::static(->text:"fonts/NotoSans-Bold.ttf\u{0}"))
    $d_font_mono = desk::load_font(raw::static(->text:"fonts/NotoSansMono-Regular.ttf\u{0}"))
    if $d_font_ui ~ 0 or $d_font_bold ~ 0 or $d_font_mono ~ 0 :: {
        desk::fatal(cs::z(raw::static(->text:"Required fonts were not loaded from the boot modules.\n\nExpected GRUB modules named:\n  fonts/NotoSans-Regular.ttf\n  fonts/NotoSans-Bold.ttf\n  fonts/NotoSansMono-Regular.ttf\n\nRebuild the ISO with run.sh or run.ps1 so grub.cfg lists build/iso/boot/assets.\u{0}")))
    }
}

def desk::default_wallpaper() :: {
    $chosen = 0
    for $i in 0 to $d_wall_count :: {
        if cs::eq(wall::name($i), cs::z(raw::static(->text:"Fabric Blue\u{0}"))) :: {
            $chosen = $i
        }
    }
    wall::set($chosen)
}

def desk::welcome() :: {
    txt::begin($d_toast_title, 48)
    txt::add(raw::static(->text:"Welcome to FOS"))
    txt::begin($d_toast_body, 96)
    txt::int(os::module_count())
    txt::add(raw::static(->text:" assets loaded. Press Super or click F to open the launcher."))
    desk::toast_show()
}

def desk::setup() :: {
    desk::allocate()
    app::init()
    $d_boot_ms = os::ms()
    desk::screen_size()
    gfx::init($d_sw, $d_sh)
    while $gfx_px ~ 0 :: {
        os::idle()
    }
    desk::fonts()
    desk::theme_apply(false)
    $module = os::module_find(cs::z(raw::static(->text:"cursors/left_ptr.png\u{0}")))
    if $module !~ 0 :: {
        $d_cursor = png::decode(mem::u64($module + 8), mem::u64($module + 16))
    }
    wall::scan()
    desk::default_wallpaper()
    $d_mouse_x = num::div($d_sw, 2)
    $d_mouse_y = num::div($d_sh, 2)
    desk::open_app(0)
    desk::open_app(2)
    desk::raise(desk::find_app(0))
    desk::welcome()
    ui::damage_all()
}

def desk::main() :: {
    desk::setup()
    $old_x = $d_mouse_x - 4
    $old_y = $d_mouse_y - 4
    while true :: {
        $moment = os::ms()
        desk::poll_keyboard()
        desk::poll_mouse()
        desk::timers($moment)
        if $d_hover_dirty :: {
            desk::update_hover()
        }
        $cx = $d_mouse_x - 4
        $cy = $d_mouse_y - 4
        if not box::empty($d_damage) :: {
            desk::redraw($cx, $cy, $old_x, $old_y)
        } else :: {
            desk::cursor($cx, $cy, $old_x, $old_y)
        }
        $old_x = $cx
        $old_y = $cy
        os::idle()
    }
}

