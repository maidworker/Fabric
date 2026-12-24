$hits = 0
$last_vector = 0

@unsafe
def serial($c $[number]) :: {
    asm::outb(->port:1016, ->value:$c)
}

def say($msg $[raw::Block]) :: {
    $n = raw::size(->block:$msg)
    $i = 0
    while $i < $n :: {
        serial(raw::load(->block:$msg, ->offset:$i, ->type:"u8"))
        $i++
    }
}

def put_num($value $[number]) :: {
    if $value < 0 :: {
        serial(45)
        put_num(0 - $value)
        return
    }
    if $value >= 10 :: {
        put_num($value // 10)
    }
    serial(48 + $value % 10)
}

def line($label $[raw::Block], $value $[number]) :: {
    say($label)
    put_num($value)
    serial(10)
}

@unsafe
def quit($code $[number]) :: {
    asm::outl(->port:244, ->value:$code)
    asm::hlt()
}

@unsafe
def gate($idt $[raw::Block], $vector $[number]) :: {
    $at = $vector * 16
    $handler = asm::isr_stub(->vector:$vector)
    raw::store(->block:$idt, ->offset:$at, ->type:"u16", ->value:$handler % 65536)
    raw::store(->block:$idt, ->offset:$at + 2, ->type:"u16", ->value:8)
    raw::store(->block:$idt, ->offset:$at + 4, ->type:"u8", ->value:0)
    raw::store(->block:$idt, ->offset:$at + 5, ->type:"u8", ->value:142)
    raw::store(->block:$idt, ->offset:$at + 6, ->type:"u16", ->value:($handler // 65536) % 65536)
    raw::store(->block:$idt, ->offset:$at + 8, ->type:"u32", ->value:$handler // 4294967296)
    raw::store(->block:$idt, ->offset:$at + 12, ->type:"u32", ->value:0)
}

@interrupt("3")
def on_breakpoint($vector $[number], $error $[number], $frame $[number]) :: {
    $hits += 1
    $last_vector = $vector
}

@unsafe
@interrupt("14")
def on_page_fault($vector $[number], $error $[number], $frame $[number]) :: {
    line(raw::static(->text:"page fault vector "), $vector)
    line(raw::static(->text:"page fault error "), $error)
    line(raw::static(->text:"page fault cr2 "), asm::read_cr2())
    $regs $[raw::Block] >> raw::map(->address:$frame, ->length:176)
    line(raw::static(->text:"saved rip "), raw::load(->block:$regs, ->offset:136, ->type:"u64"))
    quit(5)
}

@panic_handler
def on_panic($code $[number], $function $[number], $pc $[number]) :: {
    line(raw::static(->text:"panic code "), $code)
    line(raw::static(->text:"panic in function "), $function)
    quit(3)
}

def boom($divisor $[number]) -> $[number] :: {
    return 10 // $divisor
}

@unsafe
@entry
def kmain() :: {
    say(raw::static(->text:"kernel up\n"))
    $scratch $[raw::Block] >> raw::map(->address:3145728, ->length:4096)
    raw::volatile_store(->block:$scratch, ->offset:0, ->type:"u32", ->value:3)
    line(raw::static(->text:"volatile "), raw::volatile_load(->block:$scratch, ->offset:0, ->type:"u32"))
    line(raw::static(->text:"sqrt2*1000 "), calc::floor(->value:calc::sqrt(->value:2) * 1000))
    line(raw::static(->text:"2^0.5*1000 "), calc::floor(->value:calc::pow(->base:2, ->exponent:0.5) * 1000))
    line(raw::static(->text:"mod "), 17.5 % 5)
    $idt $[raw::Block] >> raw::map(->address:3149824, ->length:4096)
    gate($idt, 3)
    gate($idt, 14)
    $descriptor $[raw::Block] >> raw::map(->address:3154000, ->length:16)
    raw::store(->block:$descriptor, ->offset:0, ->type:"u16", ->value:4095)
    raw::store(->block:$descriptor, ->offset:2, ->type:"u64", ->value:3149824)
    asm::lidt(->address:3154000)
    asm::int3()
    asm::int3()
    line(raw::static(->text:"breakpoints "), $hits)
    line(raw::static(->text:"last vector "), $last_vector)
    line(raw::static(->text:"ten over five "), boom(5))
    $void $[raw::Block] >> raw::map(->address:5368709120, ->length:8)
    line(raw::static(->text:"unreachable "), raw::load(->block:$void, ->offset:0, ->type:"u8"))
}
