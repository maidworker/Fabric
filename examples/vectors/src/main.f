* put io from fabric

$stdout $[io::Stdout] >> io::stdout()

$eye $[raw::Block] >> raw::alloc(->bytes:24)
$out $[raw::Block] >> raw::alloc(->bytes:24)
$view $[raw::Block] >> raw::alloc(->bytes:128)
$proj $[raw::Block] >> raw::alloc(->bytes:128)
$both $[raw::Block] >> raw::alloc(->bytes:128)

linear::vec3_set($eye, 0, 0, 0 - 5)
linear::mat4_translation($view, 0, 0, 3)
linear::mat4_perspective($proj, calc::radians(->degrees:60), 16 / 9, 0.1, 100)
linear::mat4_mul($both, $proj, $view)
linear::mat4_transform_point($out, $both, $eye)

emit $stdout {
    io::push(str::format("ndc = ({:.4}, {:.4}, {:.4})\n", linear::vec3_x($out), linear::vec3_y($out), linear::vec3_z($out)))
}

raw::free(move $eye)
raw::free(move $out)
raw::free(move $view)
raw::free(move $proj)
raw::free(move $both)
