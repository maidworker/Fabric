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
