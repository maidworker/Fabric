def f($a $[number]) :: {
    return $a
}
$x = f(1, 2)
^ expect-error: E0401
