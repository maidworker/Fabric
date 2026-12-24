@unsafe
@entry
def kmain() :: {
    $s = "ab" + "cd"
    asm::hlt()
}
