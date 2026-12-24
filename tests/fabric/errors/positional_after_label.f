def f($a, $b) :: {
    return $a
}
$x = f(->a:1, 2)
^ expect-error: E0111
