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
