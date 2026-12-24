$stdout $[io::Stdout] >> io::stdout()
$trace $[number] = 0

def check($out $[io::Sink], $name $[string], $pass $[bool]) :: {
    emit $out {
        if $pass :: {
            io::push($name + ": ok\n")
        } else :: {
            io::push($name + ": FAIL\n")
        }
    }
}

def take($a $[number], $b $[number]) :: {
    return $a - $b
}

def area($w $[number], $h $[number] = 1) :: {
    return $w * $h
}

def mark($digit $[number]) :: {
    $trace = $trace * 10 + $digit
    return $digit
}

check($stdout, "labels in any order", take(->b:1, ->a:10) == 9)
check($stdout, "positional then labeled", take(10, ->b:1) == 9)
check($stdout, "default used", area(->w:4) == 4)
check($stdout, "positional default used", area(4) == 4)
check($stdout, "default overridden", area(->h:3, ->w:4) == 12)

$r = take(->b:mark(1), ->a:mark(2))
check($stdout, "source order evaluation", $trace == 12)
check($stdout, "result follows parameters", $r == 1)

check(
    $stdout,
    "multi-line call",
    take(
        ->a:5,
        ->b:2
    ) == 3
)

^ expect: labels in any order: ok
^ expect: positional then labeled: ok
^ expect: default used: ok
^ expect: positional default used: ok
^ expect: default overridden: ok
^ expect: source order evaluation: ok
^ expect: result follows parameters: ok
^ expect: multi-line call: ok
