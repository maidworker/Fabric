$d $[ink::Window] >> ink::open(->title:"x")
$f $[brew::Frame] >> ink::frame(->window:$d)
emit $f {
    io::push("x")
}
^ expect-error: E0602
