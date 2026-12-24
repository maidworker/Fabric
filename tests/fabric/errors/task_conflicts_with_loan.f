$n = 0
def bump() :: {
    %sync : yield(1)
    $n = $n + 1
}
borrow $n {
    %task : bump()
}
^ expect-error: E0506
