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
