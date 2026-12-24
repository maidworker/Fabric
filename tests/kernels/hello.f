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

@unsafe
@entry
def kmain() :: {
    say(raw::static(->text:"hello from fabric\n"))
    asm::outl(->port:244, ->value:0)
    asm::hlt()
}
