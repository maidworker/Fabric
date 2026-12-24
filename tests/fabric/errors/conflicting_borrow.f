$a = 1
borrow $a {
    borrow $a exclusive {
        $b = $a
    }
}
^ expect-error: E0504
