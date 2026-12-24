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

$fixed $[ink::Window] >> ink::open(->title:"fixed", ->width:10, ->height:10, ->resizable:false)
$free $[ink::Window] >> ink::open(->title:"free", ->width:10, ->height:10)

react::tick(->continuous:false)
check($stdout, "initial redraw is due", react::due(->window:$free))

$frame $[brew::Frame] >> ink::frame(->window:$free)
emit $frame {
    brew::clear(->color:0x123456)
}
ink::present(->window:$free, ->frame:$frame)
check($stdout, "present clears the redraw", react::due(->window:$free) == false)

react::tick(->continuous:false)
check($stdout, "nothing requested, nothing due", react::due(->window:$free) == false)

ink::redraw(->window:$free)
react::tick(->continuous:false)
check($stdout, "requested redraw is due", react::due(->window:$free))

eng::post(->window:$fixed, ->kind:"resize", ->x:50, ->y:50)
eng::post(->window:$free, ->kind:"resize", ->x:50, ->y:30)
react::tick(->continuous:false)
check($stdout, "fixed window ignores OS resize", ink::width($fixed) == 10)
check($stdout, "resizable window follows OS resize", ink::width($free) == 50 and ink::height($free) == 30)

ink::set_title(->window:$free, ->title:"renamed")
check($stdout, "title can change", ink::title($free) == "renamed")

ink::resize(->window:$fixed, ->width:20, ->height:20)
check($stdout, "program may resize a fixed window", ink::width($fixed) == 20)

ink::close(->window:move $fixed)
check($stdout, "other windows survive a close", ink::width($free) == 50)

^ expect: initial redraw is due: ok
^ expect: present clears the redraw: ok
^ expect: nothing requested, nothing due: ok
^ expect: requested redraw is due: ok
^ expect: fixed window ignores OS resize: ok
^ expect: resizable window follows OS resize: ok
^ expect: title can change: ok
^ expect: program may resize a fixed window: ok
^ expect: other windows survive a close: ok
