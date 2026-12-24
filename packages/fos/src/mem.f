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
