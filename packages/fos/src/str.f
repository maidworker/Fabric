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
