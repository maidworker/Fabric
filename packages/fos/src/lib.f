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
