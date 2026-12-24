* put io from fabric

$stdout $[io::Stdout] >> io::stdout()

def show($out $[io::Sink], $label $[string], $value $[number]) :: {
    emit $out {
        io::push($label + "=" + str::from_number(->value:$value, ->decimals:4) + "\n")
    }
}

$table $[rack::Rack] >> rack::table(->columns:"x:f32, vx:f32", ->capacity:16)
for $n in 0 to 11 :: {
    $e = rack::spawn(->rack:$table)
    rack::set(->rack:$table, ->column:"x", ->entity:$e, ->value:$n)
    rack::set(->rack:$table, ->column:"vx", ->entity:$e, ->value:2)
}
$xs $[raw::Block] >> rack::column(->rack:$table, ->name:"x")
$vs $[raw::Block] >> rack::column(->rack:$table, ->name:"vx")
$count = rack::count(->rack:$table)

show($stdout, "sum_before", linear::sum_f32($xs, $count))
linear::axpy_f32($xs, $vs, 0.5, $count)
show($stdout, "sum_after", linear::sum_f32($xs, $count))
show($stdout, "dot", linear::dot_f32($xs, $vs, $count))
linear::scale_f32($xs, 2, $count)
show($stdout, "scaled", linear::sum_f32($xs, $count))
show($stdout, "tail", rack::get(->rack:$table, ->column:"x", ->entity:rack::entity(->rack:$table, ->row:10)))

$gen $[rand::Gen] >> rand::seed(->seed:7)
$unit $[raw::Block] >> raw::alloc(->bytes:24)
linear::vec3_random_unit($unit, $gen)
show($stdout, "unit", linear::vec3_length($unit))

^ expect: sum_before=55.0000
^ expect: sum_after=66.0000
^ expect: dot=132.0000
^ expect: scaled=132.0000
^ expect: tail=22.0000
^ expect: unit=1.0000
