* put io from fabric

$stdout $[io::Stdout] >> io::stdout()
$log $[number] = 0

def say($out $[io::Sink], $text $[string]) :: {
    emit $out {
        io::push($text)
    }
}

def classify($n $[number]) -> $[string] :: {
    if $n < 0 :: {
        return "negative\n"
    } else if $n == 0 :: {
        return "zero\n"
    } else :: {
        return "positive\n"
    }
}

def bump() :: {
    $log++
}

say($stdout, classify(-3))
say($stdout, classify(0))
say($stdout, classify(7))

$count $[number] = 0
while $count < 3 :: {
    $count++
    if $count == 2 :: {
        $count++
    }
}
if $count == 3 :: say($stdout, "guard ok\n")
if $count == 99 :: say($stdout, "guard wrongly ran\n")
if $count == 3 :: {
    if $count > 2 :: {
        say($stdout, "nested ok\n")
    } else :: {
        say($stdout, "nested wrong\n")
    }
}

^ expect: negative
^ expect: zero
^ expect: positive
^ expect: guard ok
^ expect: nested ok
