$d $[ink::Window] >> ink::open(->title:"x", ->width:4, ->height:4)
$a $[brew::Frame] >> ink::frame(->window:$d)
emit $a {
    $v = brew::sample(->x:4, ->y:0)
}
^ expect-runtime-error: outside the frame
