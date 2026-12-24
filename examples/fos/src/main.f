^ Freestanding FOS ABI smoke test.
^ Build with: fabric build --freestanding --boot multiboot src/main.f -o build/fos-smoke.elf

@unsafe
def serial_byte($value $[number]) :: {
    asm::outb(->port:1016, ->value:$value)
}

@unsafe
@entry
def kmain() :: {
    $rect $[raw::Block] >> raw::map(->address:0x500000, ->length:16)
    fos::rect_set($rect, 10, 20, 100, 60)

    $other $[raw::Block] >> raw::map(->address:0x500100, ->length:16)
    fos::rect_set($other, 50, 40, 10, 10)

    $window $[raw::Block] >> raw::map(->address:0x501000, ->length:40)
    FosWindow::set_flags($window, 0, 1)
    fos::window_set_bounds($window, 10, 20, 100, 60)

    $color $[raw::Block] >> raw::map(->address:0x502000, ->length:4)
    FosColor::set_r($color, 0, 17)
    FosColor::set_g($color, 0, 34)
    FosColor::set_b($color, 0, 51)
    FosColor::set_a($color, 0, 255)

    $copy $[raw::Block] >> raw::map(->address:0x503000, ->length:4)
    fos::memory_fill($copy, 4, 0)
    fos::memory_copy($copy, $color, 4)
    $copy_ok = raw::load(->block:$copy, ->offset:0, ->type:"u32") == 0xFF332211

    $layouts_ok = fos::rect_bytes() == 16 and fos::color_bytes() == 4 and fos::window_bytes() == 40 and fos::theme_bytes() == 24 and fos::app_entry_bytes() == 40 and fos::api_bytes() == 72
    $behavior_ok = fos::rect_contains($rect, 50, 40) and fos::rect_intersects($rect, $other) and fos::window_is_visible($window) and fos::color_argb32($color) == 0xFF112233 and $copy_ok

    if $layouts_ok and $behavior_ok :: {
        serial_byte(72)
        serial_byte(73)
        serial_byte(84)
    } else :: {
        serial_byte(70)
        serial_byte(65)
        serial_byte(73)
        serial_byte(76)
    }

    serial_byte(10)
    asm::outl(->port:244, ->value:0)
    asm::hlt()
}
