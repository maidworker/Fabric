$d $[ink::Window] >> ink::open(->title:"x")
$a $[brew::Frame] >> ink::frame(->window:$d)
$b $[brew::Frame] >> ink::frame(->window:$d)
^ expect-runtime-error: outstanding frame
