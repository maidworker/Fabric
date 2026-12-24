* put ink, brew, eng, react from fabric

$display $[ink::Window] >> ink::open(
    ->title:"Echoes of the Fallen King",
    ->width:160,
    ->height:90,
    ->resizable:false
)

$hue $[number] = 0x3050A0
$x $[number] = 0
$frames $[number] = 0

def shimmer() :: {
    while true :: {
        %sync : yield(48)
        $hue = $hue + 0x101010
    }
}

%task : shimmer()

while react::tick(->dt:16) :: {
    while eng::next(->window:$display) :: {
        if eng::kind(->window:$display) == "key" and eng::pressed(->window:$display) :: {
            eng::post(->window:$display, ->kind:"close")
        }
    }
    if react::due(->window:$display) :: {
        $frame $[brew::Frame] >> ink::frame(->window:$display)
        emit $frame {
            brew::clear(->color:0x101020)
            brew::line(->x1:0, ->y1:70, ->x2:159, ->y2:70, ->color:0x808080)
            brew::draw(->x:$x, ->y:50, ->width:20, ->height:20, ->color:$hue)
            brew::draw(->x:$x, ->y:50, ->width:20, ->height:20, ->color:0xFFFFFF, ->alpha:60)
        }
        ink::present(->window:$display, ->frame:$frame)
        $x = $x + 6
        $frames++
    }
    if $frames == 20 :: {
        eng::post(->window:$display, ->kind:"key", ->key:"escape")
    }
}
