* put ink, brew, eng, react from fabric

$display $[ink::Window] >> ink::open(
    ->title:"Echoes of the Fallen King",
    ->width:320,
    ->height:180,
    ->resizable:true
)

$frame $[brew::Frame] >> ink::frame(->window:$display)

emit $frame {
    brew::clear(->color:0x101020)
    brew::draw(
        ->x:120,
        ->y:80,
        ->width:240,
        ->height:120,
        ->color:0xFFFFFF
    )
}

ink::present(->window:$display, ->frame:$frame)
