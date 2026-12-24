* put ink, brew, eng, react from fabric

$display $[ink::Window] >> ink::open(
    ->title:"Basic Window",
    ->width:640,
    ->height:360
)

while react::tick() :: {
    while eng::next(->window:$display) :: {
        if eng::kind(->window:$display) == "key" and eng::key(->window:$display) == "escape" :: {
            eng::stop()
        }
    }

    if react::due(->window:$display) :: {
        $frame $[brew::Frame] >> ink::frame(->window:$display)
        emit $frame {
            brew::clear(->color:0x101020)
            brew::draw(->x:270, ->y:130, ->width:100, ->height:100, ->color:0xEBBE5A)
        }
        ink::present(->window:$display, ->frame:$frame)
    }
}
