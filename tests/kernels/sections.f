@unsafe
@section(".text.boot")
@export("probe")
def probe($address $[number]) -> $[number] :: {
    $r $[raw::Block] >> raw::map(->address:$address, ->length:64)
    raw::volatile_store(->block:$r, ->offset:0, ->type:"u32", ->value:1)
    raw::volatile_store(->block:$r, ->offset:0, ->type:"u32", ->value:2)
    $a = raw::volatile_load(->block:$r, ->offset:4, ->type:"u32")
    $b = raw::volatile_load(->block:$r, ->offset:4, ->type:"u32")
    return $a + $b
}

@unsafe
@export("plain")
def plain($address $[number]) -> $[number] :: {
    $r $[raw::Block] >> raw::map(->address:$address, ->length:64)
    raw::store(->block:$r, ->offset:0, ->type:"u32", ->value:1)
    raw::store(->block:$r, ->offset:0, ->type:"u32", ->value:2)
    $a = raw::load(->block:$r, ->offset:4, ->type:"u32")
    $b = raw::load(->block:$r, ->offset:4, ->type:"u32")
    return $a + $b
}
