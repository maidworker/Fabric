$ticks = 0

@unsafe
def serial($c $[number]) :: {
    asm::outb(->port:1016, ->value:$c)
}

@extern("fabric_swap_halves")
def swap_halves($x $[number]) -> $[number] :: {
    return $x
}

@unsafe
@naked
@export("fabric_swap_halves")
def swap_halves_impl() :: {
    asm::text(->source:"cvttsd2si rax, xmm0")
    asm::text(->source:"ror eax, 16")
    asm::text(->source:"cvtsi2sd xmm0, rax")
    asm::text(->source:"ret")
}

@init
def first() :: {
    $ticks += 1
}

@init
def second() :: {
    $ticks += 10
}

@unsafe
def probe($b $[raw::Block]) -> $[number] :: {
    asm::inline(->source:"pushfq\npop rax\nand eax, 0x200")
    return 0
}

@unsafe
@entry
def kmain() :: {
    serial(48 + $ticks // 10)
    serial(48 + $ticks % 10)
    serial(10)
    $r = swap_halves(65536 * 3 + 2)
    serial(48 + $r // 65536)
    serial(48 + $r % 65536)
    serial(10)
    asm::inline(->source:"mov rcx, 3\nagain:\ndec rcx\njnz again")
    serial(79)
    serial(75)
    serial(10)
    asm::outl(->port:244, ->value:0)
}
