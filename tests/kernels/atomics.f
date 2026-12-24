@packed
@size(10)
struct Descriptor :: {
    $limit $[u16]
    $base $[u64]
}

@unsafe
def serial($c $[number]) :: {
    asm::outb(->port:1016, ->value:$c)
}

def put_num($value $[number]) :: {
    if $value >= 10 :: {
        put_num($value // 10)
    }
    serial(48 + $value % 10)
}

def say($msg $[raw::Block]) :: {
    $n = raw::size(->block:$msg)
    $i = 0
    while $i < $n :: {
        serial(raw::load(->block:$msg, ->offset:$i, ->type:"u8"))
        $i++
    }
}

def line($label $[raw::Block], $value $[number]) :: {
    say($label)
    put_num($value)
    serial(10)
}

@unsafe
def acquire($lock $[raw::Block]) -> $[number] :: {
    $spins = 0
    while raw::atomic_cas(->block:$lock, ->offset:0, ->type:"u32", ->expected:0, ->desired:1, ->order:"acquire") !~ 0 :: {
        $spins++
        asm::pause()
    }
    return $spins
}

def unlock($lock $[raw::Block]) :: {
    raw::atomic_store(->block:$lock, ->offset:0, ->type:"u32", ->value:0, ->order:"release")
}

@unsafe
def quit($code $[number]) :: {
    asm::outl(->port:244, ->value:$code)
    asm::hlt()
}

@unsafe
@entry
def kmain() :: {
    $shared $[raw::Block] >> raw::map(->address:3145728, ->length:4096)
    raw::fill(->block:$shared, ->offset:0, ->length:4096, ->value:0)
    line(raw::static(->text:"spins "), acquire($shared))
    line(raw::static(->text:"held "), raw::atomic_load(->block:$shared, ->offset:0, ->type:"u32"))
    unlock($shared)
    line(raw::static(->text:"free "), raw::atomic_load(->block:$shared, ->offset:0, ->type:"u32"))
    $i = 0
    while $i < 5 :: {
        raw::atomic_add(->block:$shared, ->offset:8, ->type:"u64", ->value:3)
        $i++
    }
    raw::fence(->order:"seq_cst")
    raw::compiler_fence()
    line(raw::static(->text:"count "), raw::atomic_load(->block:$shared, ->offset:8, ->type:"u64"))
    Descriptor::set_limit($shared, 64, 4095)
    Descriptor::set_base($shared, 64, 3145728)
    line(raw::static(->text:"size "), Descriptor::sizeof())
    line(raw::static(->text:"align "), Descriptor::alignof())
    line(raw::static(->text:"base offset "), Descriptor::offset_base())
    line(raw::static(->text:"limit "), Descriptor::get_limit($shared, 64))
    line(raw::static(->text:"base "), Descriptor::get_base($shared, 64))
    line(raw::static(->text:"cpuid ok "), asm::cpuid_eax(->leaf:0, ->subleaf:0) // 1000000)
    quit(0)
}
