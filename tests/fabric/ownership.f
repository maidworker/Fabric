* put io from fabric

$stdout $[io::Stdout] >> io::stdout()

def say($out $[io::Sink], $text $[string]) :: {
    emit $out {
        io::push($text)
    }
}

def total($values $[number]) -> $[number] :: {
    borrow $values {
        return $values * 2
    }
}

$level $[number] = 21
borrow $level {
    $doubled $[number] = total($level)
}
$level = 5
borrow $level exclusive {
    $level++
    $level += 4
}
$taken $[number] = move $level
$level = 100

say($stdout, "doubled\n")
if $doubled == 42 :: say($stdout, "borrow ok\n")
if $taken == 10 :: say($stdout, "exclusive writes ok\n")
if $level == 100 :: say($stdout, "reassign after move ok\n")

^ expect: doubled
^ expect: borrow ok
^ expect: exclusive writes ok
^ expect: reassign after move ok
