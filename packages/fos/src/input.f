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
