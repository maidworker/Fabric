$d $[ink::Window] >> ink::open(->title:"x")
$a $[brew::Frame] >> ink::frame(->window:$d)
ink::present(->window:$d, ->frame:$a)
emit $a {
    brew::clear(->color:0)
}
^ expect-runtime-error: no longer valid
