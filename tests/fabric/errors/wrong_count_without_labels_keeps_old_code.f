def f($a $[number], $b $[number]) :: {
    return $a + $b
}
$x = f(1)
^ expect-error: E0401
