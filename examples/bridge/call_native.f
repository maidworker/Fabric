* put io from fabric

$stdout $[io::Stdout] >> io::stdout()
$math $[bridge::Lib] >> bridge::open(->path:"native_math")

def report($out $[io::Sink], $label $[string], $value $[number]) :: {
    emit $out {
        io::push($label)
        io::push("\n")
    }
}

$h = bridge::call($math, "distance(f64, f64) -> f64", 3, 4)
$g = bridge::call($math, "gcd(i64, i64) -> i64", 84, 36)
$n = bridge::call($math, "shout_len(str) -> i32", "fabric")

emit $stdout {
    if $h == 5 and $g == 12 and $n == 6 :: {
        io::push("native calls ok\n")
    } else :: {
        io::push("native calls FAILED\n")
    }
}
bridge::close(move $math)
