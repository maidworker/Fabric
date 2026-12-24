* put io from fabric

$stdout $[io::Stdout] >> io::stdout()

def show($out $[io::Sink], $label $[string], $value $[number]) :: {
    emit $out {
        io::push($label + "=" + str::from_number(->value:$value, ->decimals:4) + "\n")
    }
}

$a $[raw::Block] >> raw::alloc(->bytes:24)
$b $[raw::Block] >> raw::alloc(->bytes:24)
$c $[raw::Block] >> raw::alloc(->bytes:24)
linear::vec3_set($a, 1, 0, 0)
linear::vec3_set($b, 0, 1, 0)
linear::vec3_cross($c, $a, $b)
show($stdout, "cross_z", linear::vec3_z($c))
linear::vec3_set($a, 3, 4, 12)
show($stdout, "length", linear::vec3_length($a))
linear::vec3_normalize($c, $a)
show($stdout, "unit", linear::vec3_length($c))
show($stdout, "dot", linear::vec3_dot($a, $a))

$m $[raw::Block] >> raw::alloc(->bytes:128)
$n $[raw::Block] >> raw::alloc(->bytes:128)
$o $[raw::Block] >> raw::alloc(->bytes:128)
linear::mat4_translation($m, 1, 2, 3)
linear::mat4_scaling($n, 2, 2, 2)
linear::mat4_mul($o, $m, $n)
linear::vec3_set($a, 1, 1, 1)
linear::mat4_transform_point($c, $o, $a)
show($stdout, "px", linear::vec3_x($c))
show($stdout, "py", linear::vec3_y($c))
show($stdout, "pz", linear::vec3_z($c))
show($stdout, "det", linear::mat4_determinant($o))

linear::mat4_rotation_z($m, calc::pi() / 2)
linear::vec3_set($a, 1, 0, 0)
linear::mat4_transform_point($c, $m, $a)
show($stdout, "rx", linear::vec3_x($c))
show($stdout, "ry", linear::vec3_y($c))

linear::mat4_translation($m, 5, 0, 0)
$ok = linear::mat4_inverse($n, $m)
linear::mat4_mul($o, $m, $n)
show($stdout, "inv_ok", calc::abs(->value:linear::mat4_get($o, 0, 0) - 1) + calc::abs(->value:linear::mat4_get($o, 0, 3)))
linear::mat4_zero($m)
if not linear::mat4_inverse($n, $m) :: {
    emit $stdout {
        io::push("singular\n")
    }
}

$q = linear::f3_cross(linear::f3(1, 0, 0), linear::f3(0, 1, 0))
show($stdout, "simd_cross_z", linear::f4_z($q))
show($stdout, "simd_length", linear::f3_length(linear::f4(3, 4, 12, 99)))
show($stdout, "simd_unit", linear::f3_length(linear::f3_normalize(linear::f3(0, 3, 4))))

$s $[raw::Block] >> raw::alloc(->bytes:64)
$t $[raw::Block] >> raw::alloc(->bytes:64)
$u $[raw::Block] >> raw::alloc(->bytes:64)
linear::m4f_identity($s)
linear::m4f_store($s, 3, linear::f4(1, 2, 3, 1))
linear::m4f_identity($t)
linear::m4f_store($t, 0, linear::f4(2, 0, 0, 0))
linear::m4f_store($t, 1, linear::f4(0, 2, 0, 0))
linear::m4f_store($t, 2, linear::f4(0, 0, 2, 0))
linear::m4f_mul($u, $s, $t)
$moved = linear::m4f_mul_vec($u, linear::f4(1, 1, 1, 1))
show($stdout, "simd_px", linear::f4_x($moved))
show($stdout, "simd_py", linear::f4_y($moved))
show($stdout, "simd_pz", linear::f4_z($moved))
raw::free(move $s)
raw::free(move $t)
raw::free(move $u)

raw::free(move $a)
raw::free(move $b)
raw::free(move $c)
raw::free(move $m)
raw::free(move $n)
raw::free(move $o)

^ expect: cross_z=1.0000
^ expect: length=13.0000
^ expect: unit=1.0000
^ expect: dot=169.0000
^ expect: px=3.0000
^ expect: py=4.0000
^ expect: pz=5.0000
^ expect: det=8.0000
^ expect: rx=0.0000
^ expect: ry=1.0000
^ expect: inv_ok=0.0000
^ expect: singular
^ expect: simd_cross_z=1.0000
^ expect: simd_length=13.0000
^ expect: simd_unit=1.0000
^ expect: simd_px=3.0000
^ expect: simd_py=4.0000
^ expect: simd_pz=5.0000
