$a = 1
borrow $a {
    $b = move $a
}
^ expect-error: E0505
