* put ink, brew from fabric

$stdout $[io::Stdout] >> io::stdout()

$display $[ink::Window] >> ink::open(->title:"trace", ->width:32, ->height:32)

for $round in 0 to 3 :: {
    $frame $[brew::Frame] >> ink::frame(->window:$display)
    emit $frame {
        brew::clear(->color:0x000000)
        brew::draw(->x:1, ->y:1, ->width:4, ->height:4, ->color:0xFFFFFF)
    }
    ink::present(->window:$display, ->frame:$frame)
}

emit $stdout {
    io::push(str::format("draws {}\n", trace::counter(->name:"draw_calls")))
    io::push(str::format("presents {}\n", trace::counter(->name:"presents")))
    io::push(str::format("frames {}\n", trace::frames()))
}

^ expect: draws 6
^ expect: presents 3
^ expect: frames 3
