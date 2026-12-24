def f() :: {
    %sync : yield(->delay:1)
}
^ expect-error: E0415
