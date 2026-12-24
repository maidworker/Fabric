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
