@extern("add_three")
def add_three($x $[number]) -> $[number] :: {
    return $x
}

@unsafe
def serial($c $[number]) :: {
    asm::outb(->port:1016, ->value:$c)
}

@unsafe
@entry
def kmain() :: {
    serial(48 + add_three(4))
    serial(10)
    asm::outl(->port:244, ->value:0)
}
