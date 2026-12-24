def f($a) :: {
    return $a
}
$x = f(->a 1)
^ expect-error: E0112
