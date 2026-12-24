$d $[ink::Window] >> ink::open(->title:"x")
$a $[brew::Frame] >> ink::frame(->window:$d)
emit $a {
    brew::clear(->color:16777216)
}
^ expect-runtime-error: color must be
