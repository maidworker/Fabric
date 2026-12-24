def f($a $[number]) :: {
    return $a
}
$x = f(1, ->a:2)
^ expect-error: E0410
