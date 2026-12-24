* put ink, brew, eng, react from fabric

$stdout $[io::Stdout] >> io::stdout()

def wind_worker($seed $[number], $samples $[number]) -> $[number] :: {
    $w_total = 0
    for $w_i in 0 to $samples :: {
        $w_total += rand::fbm2(->x:$w_i * 0.37, ->y:$w_i * 0.11, ->octaves:3, ->seed:$seed)
    }
    return $w_total / $samples
}

def spawn_embers($table $[rack::Rack], $gen $[rand::Gen], $count $[number], $wind $[number], $width $[number]) :: {
    for $s_i in 0 to $count :: {
        $s_e = rack::spawn(->rack:$table)
        rack::set(->rack:$table, ->column:"x", ->entity:$s_e, ->value:rand::range(->gen:$gen, ->low:4, ->high:$width - 4))
        rack::set(->rack:$table, ->column:"y", ->entity:$s_e, ->value:0 - 4)
        rack::set(->rack:$table, ->column:"vx", ->entity:$s_e, ->value:rand::normal(->gen:$gen, ->deviation:6) + $wind)
        rack::set(->rack:$table, ->column:"vy", ->entity:$s_e, ->value:rand::range(->gen:$gen, ->low:10, ->high:40))
        rack::set(->rack:$table, ->column:"pull", ->entity:$s_e, ->value:90)
    }
}

def physics($table $[rack::Rack], $dt $[number]) :: {
    $p_count = rack::count(->rack:$table)
    rack::combine(->rack:$table, ->target:"vy", ->source:"pull", ->op:"add", ->scale:$dt)
    $p_x $[raw::Block] >> rack::column(->rack:$table, ->name:"x")
    $p_y $[raw::Block] >> rack::column(->rack:$table, ->name:"y")
    $p_vx $[raw::Block] >> rack::column(->rack:$table, ->name:"vx")
    $p_vy $[raw::Block] >> rack::column(->rack:$table, ->name:"vy")
    linear::axpy_f32($p_x, $p_vx, $dt, $p_count)
    linear::axpy_f32($p_y, $p_vy, $dt, $p_count)
}

def nearest_x($table $[rack::Rack], $line $[number], $fallback $[number]) -> $[number] :: {
    $n_best = $fallback
    $n_depth = 0 - 1000
    for $n_row in 0 to rack::count(->rack:$table) :: {
        $n_e = rack::entity(->rack:$table, ->row:$n_row)
        $n_y = rack::get(->rack:$table, ->column:"y", ->entity:$n_e)
        if $n_y < $line and $n_y > $n_depth :: {
            $n_depth = $n_y
            $n_best = rack::get(->rack:$table, ->column:"x", ->entity:$n_e)
        }
    }
    return $n_best
}

def collide($table $[rack::Rack], $mixer $[track::Mixer], $blip $[track::Sound], $paddle_x $[number], $paddle_y $[number], $paddle_w $[number], $height $[number]) -> $[number] :: {
    $c_score = 0
    for $c_row in rack::count(->rack:$table) - 1 to -1 step -1 :: {
        $c_e = rack::entity(->rack:$table, ->row:$c_row)
        $c_y = rack::get(->rack:$table, ->column:"y", ->entity:$c_e)
        $c_x = rack::get(->rack:$table, ->column:"x", ->entity:$c_e)
        if $c_y >= $paddle_y and $c_y < $paddle_y + 4 and $c_x >= $paddle_x - $paddle_w and $c_x <= $paddle_x + $paddle_w :: {
            track::play(->mixer:$mixer, ->sound:$blip, ->volume:0.4, ->pan:($paddle_x - 80) / 80)
            rack::despawn(->rack:$table, ->entity:$c_e)
            $c_score += 1
        } else :: {
            if $c_y > $height :: {
                rack::despawn(->rack:$table, ->entity:$c_e)
                $c_score += 1000
            }
        }
    }
    return $c_score
}

def render($frame_target $[ink::Window], $table $[rack::Rack], $paddle_x $[number], $paddle_y $[number], $paddle_w $[number], $score $[number]) :: {
    $r_frame $[brew::Frame] >> ink::frame(->window:$frame_target)
    emit $r_frame {
        brew::clear(->color:0x120c1c)
        for $r_row in 0 to rack::count(->rack:$table) :: {
            $r_e = rack::entity(->rack:$table, ->row:$r_row)
            brew::draw(->x:rack::get(->rack:$table, ->column:"x", ->entity:$r_e), ->y:rack::get(->rack:$table, ->column:"y", ->entity:$r_e), ->width:2, ->height:2, ->color:0xff7a1a)
        }
        brew::draw(->x:$paddle_x - $paddle_w, ->y:$paddle_y, ->width:$paddle_w * 2, ->height:3, ->color:0x6fd3ff)
        brew::draw(->x:0, ->y:0, ->width:$score * 2, ->height:2, ->color:0x7dff7d)
    }
    ink::present(->window:$frame_target, ->frame:$r_frame)
}

$width = 160
$height = 120
$total = 600
$dt = 1 / 60
$paddle_w = 12
$paddle_y = 108
$paddle_x = 80
$direction = 0
$auto = true
$score = 0
$missed = 0
$caught = 0
$tick = 0

if host::arg_count() > 0 :: {
    if host::arg(->index:0) == "play" :: {
        $auto = false
    }
}

$worker $[strand::Thread] >> strand::spawn("wind_worker", 11, 400)

$display $[ink::Window] >> ink::open(->title:"embers", ->width:$width, ->height:$height)
$table $[rack::Rack] >> rack::table(->columns:"x:f32, y:f32, vx:f32, vy:f32, pull:f32", ->capacity:512)
$gen $[rand::Gen] >> rand::seed(->seed:2024)
$mixer $[track::Mixer] >> track::mixer(->rate:44100)
$blip $[track::Sound] >> track::tone(->wave:"square", ->frequency:880, ->seconds:0.06)
$speaker $[track::Output] >> track::output(->backend:"null")
$samples $[raw::Block] >> raw::alloc(->bytes:735 * 8)
$wind = strand::join(move $worker) * 40

trace::budget(->name:"sys.physics", ->micros:2000)

while react::tick(->dt:16) :: {
    while eng::next(->window:$display) :: {
        if eng::kind(->window:$display) == "key" :: {
            if eng::pressed(->window:$display) :: {
                if eng::key(->window:$display) == "left" :: {
                    $direction = 0 - 1
                }
                if eng::key(->window:$display) == "right" :: {
                    $direction = 1
                }
            } else :: {
                $direction = 0
            }
        }
    }
    if react::due(->window:$display) :: {
        $tick += 1
        if $tick % 10 == 0 :: {
            trace::enter(->name:"sys.spawn")
            spawn_embers($table, $gen, 2, $wind, $width)
            trace::leave()
        }
        trace::enter(->name:"sys.physics")
        physics($table, $dt)
        trace::leave()

        if $auto :: {
            $goal = nearest_x($table, $paddle_y, $paddle_x)
            if $goal > $paddle_x + 2 :: {
                $direction = 1
            } else :: {
                if $goal < $paddle_x - 2 :: {
                    $direction = 0 - 1
                } else :: {
                    $direction = 0
                }
            }
        }
        $paddle_x = calc::clamp(->value:$paddle_x + $direction * 220 * $dt, ->low:$paddle_w, ->high:$width - $paddle_w)

        trace::enter(->name:"sys.collide")
        $result = collide($table, $mixer, $blip, $paddle_x, $paddle_y, $paddle_w, $height)
        trace::leave()
        $caught += $result % 1000
        $missed += ($result - ($result % 1000)) / 1000
        $score = $caught

        trace::enter(->name:"sys.audio")
        track::mix(->mixer:$mixer, ->block:$samples, ->offset:0, ->frames:735)
        track::submit(->output:$speaker, ->block:$samples, ->offset:0, ->frames:735)
        trace::leave()

        trace::enter(->name:"sys.render")
        render($display, $table, $paddle_x, $paddle_y, $paddle_w, $score)
        trace::leave()
        if $tick >= $total :: {
            eng::stop()
        }
    }
}

emit $stdout {
    io::push(str::format("frames {}\n", $tick))
    io::push(str::format("wind {:.3}\n", $wind))
    io::push(str::format("caught {}\n", $caught))
    io::push(str::format("missed {}\n", $missed))
    io::push(str::format("alive {}\n", rack::count(->rack:$table)))
    io::push(str::format("draw calls {}\n", trace::counter(->name:"draw_calls")))
    io::push(str::format("audio frames {}\n", track::output_frames(->output:$speaker)))
}

^ expect: frames 600
^ expect: wind 0.345
^ expect: caught 39
^ expect: missed 63
^ expect: alive 18
^ expect: draw calls 10973
^ expect: audio frames 441000
