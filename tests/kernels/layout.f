@packed
@size(7)
struct Packed :: {
    $a $[u8]
    $b $[u32]
    $c $[u16]
}

@align(16)
@size(16)
struct Wide :: {
    $a $[u32]
    $b $[u32]
}

struct Plain :: {
    $a $[u8]
    $b $[u32]
}

$r = Packed::sizeof()
$s = Wide::alignof()
$t = Packed::offset_c()
$u = Plain::sizeof()
$stdout $[io::Stdout] >> io::stdout()
emit $stdout {
    io::push(str::from_number(->value:$r))
    io::push(" ")
    io::push(str::from_number(->value:$s))
    io::push(" ")
    io::push(str::from_number(->value:$t))
    io::push(" ")
    io::push(str::from_number(->value:$u))
    io::push("\n")
}
