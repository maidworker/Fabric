* put ink, brew, eng, react from fabric

$stdout $[io::Stdout] >> io::stdout()

def check($out $[io::Sink], $name $[string], $pass $[bool]) :: {
    emit $out {
        if $pass :: {
            io::push($name + ": ok\n")
        } else :: {
            io::push($name + ": FAIL\n")
        }
    }
}

$display $[ink::Window] >> ink::open(
    ->title:"Echoes of the Fallen King",
    ->width:320,
    ->height:180,
    ->resizable:true
)
$plain $[ink::Window] >> ink::open(->title:"defaults")

check($stdout, "title", ink::title($display) == "Echoes of the Fallen King")
check($stdout, "width", ink::width($display) == 320)
check($stdout, "height", ink::height($display) == 180)
check($stdout, "resizable", ink::resizable($display))
check($stdout, "default width", ink::width($plain) == 800)
check($stdout, "default height", ink::height($plain) == 600)
check($stdout, "default resizable", ink::resizable($plain))

$frame $[brew::Frame] >> ink::frame(->window:$display)
emit $frame {
    brew::clear(->color:0x101020)
    brew::draw(->x:10, ->y:20, ->width:30, ->height:40, ->color:0xFFFFFF)
    brew::pixel(->x:200, ->y:10, ->color:0xFF0000)
    brew::line(->x1:0, ->y1:100, ->x2:49, ->y2:100, ->color:0x00FF00)
    brew::draw(->color:0xFF0000, ->alpha:128, ->height:10, ->width:10, ->y:150, ->x:150)
    brew::draw(->x:-5, ->y:-5, ->width:10, ->height:10, ->color:0x0000FF)

    check($stdout, "clear", brew::sample(->x:5, ->y:5) == 0x101020)
    check($stdout, "rect inside", brew::sample(->x:10, ->y:20) == 0xFFFFFF)
    check($stdout, "rect last pixel", brew::sample(->x:39, ->y:59) == 0xFFFFFF)
    check($stdout, "rect exclusive edge", brew::sample(->x:40, ->y:60) == 0x101020)
    check($stdout, "pixel", brew::sample(->x:200, ->y:10) == 0xFF0000)
    check($stdout, "line start", brew::sample(->x:0, ->y:100) == 0x00FF00)
    check($stdout, "line end", brew::sample(->x:49, ->y:100) == 0x00FF00)
    check($stdout, "line past end", brew::sample(->x:50, ->y:100) == 0x101020)
    check($stdout, "alpha blend", brew::sample(->x:155, ->y:155) == 0x880810)
    check($stdout, "clipped rect", brew::sample(->x:4, ->y:4) == 0x0000FF)
    check($stdout, "clipped rect edge", brew::sample(->x:5, ->y:5) == 0x101020)
}
ink::present(->window:$display, ->frame:$frame)
check($stdout, "presented", ink::frames($display) == 1)

^ expect: title: ok
^ expect: width: ok
^ expect: height: ok
^ expect: resizable: ok
^ expect: default width: ok
^ expect: default height: ok
^ expect: default resizable: ok
^ expect: clear: ok
^ expect: rect inside: ok
^ expect: rect last pixel: ok
^ expect: rect exclusive edge: ok
^ expect: pixel: ok
^ expect: line start: ok
^ expect: line end: ok
^ expect: line past end: ok
^ expect: alpha blend: ok
^ expect: clipped rect: ok
^ expect: clipped rect edge: ok
^ expect: presented: ok
