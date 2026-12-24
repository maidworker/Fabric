* put ink, brew, eng, react from fabric

$stdout $[io::Stdout] >> io::stdout()
$beat $[number] = 0
$presses $[number] = 0
$drawn $[number] = 0
$closes $[number] = 0

def check($out $[io::Sink], $name $[string], $pass $[bool]) :: {
    emit $out {
        if $pass :: {
            io::push($name + ": ok\n")
        } else :: {
            io::push($name + ": FAIL\n")
        }
    }
}

def pulse() :: {
    while true :: {
        %sync : yield(16)
        $beat++
    }
}

$display $[ink::Window] >> ink::open(->title:"loop", ->width:64, ->height:48)

%task : pulse()
eng::post(->window:$display, ->kind:"key", ->key:"space")
eng::post(->window:$display, ->kind:"key", ->key:"space", ->pressed:false)

while react::tick(->dt:16) :: {
    while eng::next(->window:$display) :: {
        if eng::kind(->window:$display) == "key" and eng::pressed(->window:$display) :: {
            $presses++
        }
        if eng::kind(->window:$display) == "close" :: {
            $closes++
        }
    }
    if react::due(->window:$display) :: {
        $frame $[brew::Frame] >> ink::frame(->window:$display)
        emit $frame {
            brew::clear(->color:0x000000)
            brew::draw(->x:$drawn, ->y:0, ->width:4, ->height:4, ->color:0xFFFFFF)
        }
        ink::present(->window:$display, ->frame:$frame)
        $drawn++
    }
    if $drawn == 5 :: {
        eng::post(->window:$display, ->kind:"close")
    }
}

check($stdout, "frames drawn", $drawn == 5)
check($stdout, "frames presented", ink::frames($display) == 5)
check($stdout, "key press seen once", $presses == 1)
check($stdout, "task advanced with ticks", $beat == 4)
check($stdout, "loop stopped by close", eng::running() == false)
check($stdout, "tick stays false after close", react::tick() == false)

^ expect: frames drawn: ok
^ expect: frames presented: ok
^ expect: key press seen once: ok
^ expect: task advanced with ticks: ok
^ expect: loop stopped by close: ok
^ expect: tick stays false after close: ok
