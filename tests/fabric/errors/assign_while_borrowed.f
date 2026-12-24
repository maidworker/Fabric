$a = 1
borrow $a {
    $a = 2
}
^ expect-error: E0501
