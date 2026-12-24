def f($a $[number], $b $[number]) :: {
    return $a + $b
}
$x = f(->a:1)
^ expect-error: E0411
