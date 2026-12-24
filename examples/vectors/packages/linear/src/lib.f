def linear::vec2_bytes() -> $[number] :: {
    return 16
}

def linear::vec3_bytes() -> $[number] :: {
    return 24
}

def linear::mat4_bytes() -> $[number] :: {
    return 128
}

def linear::vec2_set($v $[raw::Block], $x $[number], $y $[number]) :: {
    raw::store(->block:$v, ->offset:0, ->type:"f64", ->value:$x)
    raw::store(->block:$v, ->offset:8, ->type:"f64", ->value:$y)
}

def linear::vec2_x($v $[raw::Block]) -> $[number] :: {
    return raw::load(->block:$v, ->offset:0, ->type:"f64")
}

def linear::vec2_y($v $[raw::Block]) -> $[number] :: {
    return raw::load(->block:$v, ->offset:8, ->type:"f64")
}

def linear::vec2_copy($out $[raw::Block], $v $[raw::Block]) :: {
    raw::store(->block:$out, ->offset:0, ->type:"f64", ->value:raw::load(->block:$v, ->offset:0, ->type:"f64"))
    raw::store(->block:$out, ->offset:8, ->type:"f64", ->value:raw::load(->block:$v, ->offset:8, ->type:"f64"))
}

def linear::vec2_add($out $[raw::Block], $a $[raw::Block], $b $[raw::Block]) :: {
    raw::store(->block:$out, ->offset:0, ->type:"f64", ->value:raw::load(->block:$a, ->offset:0, ->type:"f64") + raw::load(->block:$b, ->offset:0, ->type:"f64"))
    raw::store(->block:$out, ->offset:8, ->type:"f64", ->value:raw::load(->block:$a, ->offset:8, ->type:"f64") + raw::load(->block:$b, ->offset:8, ->type:"f64"))
}

def linear::vec2_sub($out $[raw::Block], $a $[raw::Block], $b $[raw::Block]) :: {
    raw::store(->block:$out, ->offset:0, ->type:"f64", ->value:raw::load(->block:$a, ->offset:0, ->type:"f64") - raw::load(->block:$b, ->offset:0, ->type:"f64"))
    raw::store(->block:$out, ->offset:8, ->type:"f64", ->value:raw::load(->block:$a, ->offset:8, ->type:"f64") - raw::load(->block:$b, ->offset:8, ->type:"f64"))
}

def linear::vec2_scale($out $[raw::Block], $v $[raw::Block], $k $[number]) :: {
    raw::store(->block:$out, ->offset:0, ->type:"f64", ->value:raw::load(->block:$v, ->offset:0, ->type:"f64") * $k)
    raw::store(->block:$out, ->offset:8, ->type:"f64", ->value:raw::load(->block:$v, ->offset:8, ->type:"f64") * $k)
}

def linear::vec2_dot($a $[raw::Block], $b $[raw::Block]) -> $[number] :: {
    return (raw::load(->block:$a, ->offset:0, ->type:"f64") * raw::load(->block:$b, ->offset:0, ->type:"f64")) + (raw::load(->block:$a, ->offset:8, ->type:"f64") * raw::load(->block:$b, ->offset:8, ->type:"f64"))
}

def linear::vec2_length($v $[raw::Block]) -> $[number] :: {
    return calc::hypot(->x:raw::load(->block:$v, ->offset:0, ->type:"f64"), ->y:raw::load(->block:$v, ->offset:8, ->type:"f64"))
}

def linear::vec2_normalize($out $[raw::Block], $v $[raw::Block]) :: {
    $lin_len = linear::vec2_length($v)
    if $lin_len == 0 :: {
        raw::store(->block:$out, ->offset:0, ->type:"f64", ->value:0)
        raw::store(->block:$out, ->offset:8, ->type:"f64", ->value:0)
        return
    }
    raw::store(->block:$out, ->offset:0, ->type:"f64", ->value:raw::load(->block:$v, ->offset:0, ->type:"f64") / $lin_len)
    raw::store(->block:$out, ->offset:8, ->type:"f64", ->value:raw::load(->block:$v, ->offset:8, ->type:"f64") / $lin_len)
}

def linear::vec2_lerp($out $[raw::Block], $a $[raw::Block], $b $[raw::Block], $t $[number]) :: {
    raw::store(->block:$out, ->offset:0, ->type:"f64", ->value:calc::lerp(->from:raw::load(->block:$a, ->offset:0, ->type:"f64"), ->to:raw::load(->block:$b, ->offset:0, ->type:"f64"), ->t:$t))
    raw::store(->block:$out, ->offset:8, ->type:"f64", ->value:calc::lerp(->from:raw::load(->block:$a, ->offset:8, ->type:"f64"), ->to:raw::load(->block:$b, ->offset:8, ->type:"f64"), ->t:$t))
}

def linear::vec3_set($v $[raw::Block], $x $[number], $y $[number], $z $[number]) :: {
    raw::store(->block:$v, ->offset:0, ->type:"f64", ->value:$x)
    raw::store(->block:$v, ->offset:8, ->type:"f64", ->value:$y)
    raw::store(->block:$v, ->offset:16, ->type:"f64", ->value:$z)
}

def linear::vec3_x($v $[raw::Block]) -> $[number] :: {
    return raw::load(->block:$v, ->offset:0, ->type:"f64")
}

def linear::vec3_y($v $[raw::Block]) -> $[number] :: {
    return raw::load(->block:$v, ->offset:8, ->type:"f64")
}

def linear::vec3_z($v $[raw::Block]) -> $[number] :: {
    return raw::load(->block:$v, ->offset:16, ->type:"f64")
}

def linear::vec3_copy($out $[raw::Block], $v $[raw::Block]) :: {
    raw::store(->block:$out, ->offset:0, ->type:"f64", ->value:raw::load(->block:$v, ->offset:0, ->type:"f64"))
    raw::store(->block:$out, ->offset:8, ->type:"f64", ->value:raw::load(->block:$v, ->offset:8, ->type:"f64"))
    raw::store(->block:$out, ->offset:16, ->type:"f64", ->value:raw::load(->block:$v, ->offset:16, ->type:"f64"))
}

def linear::vec3_add($out $[raw::Block], $a $[raw::Block], $b $[raw::Block]) :: {
    raw::store(->block:$out, ->offset:0, ->type:"f64", ->value:raw::load(->block:$a, ->offset:0, ->type:"f64") + raw::load(->block:$b, ->offset:0, ->type:"f64"))
    raw::store(->block:$out, ->offset:8, ->type:"f64", ->value:raw::load(->block:$a, ->offset:8, ->type:"f64") + raw::load(->block:$b, ->offset:8, ->type:"f64"))
    raw::store(->block:$out, ->offset:16, ->type:"f64", ->value:raw::load(->block:$a, ->offset:16, ->type:"f64") + raw::load(->block:$b, ->offset:16, ->type:"f64"))
}

def linear::vec3_sub($out $[raw::Block], $a $[raw::Block], $b $[raw::Block]) :: {
    raw::store(->block:$out, ->offset:0, ->type:"f64", ->value:raw::load(->block:$a, ->offset:0, ->type:"f64") - raw::load(->block:$b, ->offset:0, ->type:"f64"))
    raw::store(->block:$out, ->offset:8, ->type:"f64", ->value:raw::load(->block:$a, ->offset:8, ->type:"f64") - raw::load(->block:$b, ->offset:8, ->type:"f64"))
    raw::store(->block:$out, ->offset:16, ->type:"f64", ->value:raw::load(->block:$a, ->offset:16, ->type:"f64") - raw::load(->block:$b, ->offset:16, ->type:"f64"))
}

def linear::vec3_scale($out $[raw::Block], $v $[raw::Block], $k $[number]) :: {
    raw::store(->block:$out, ->offset:0, ->type:"f64", ->value:raw::load(->block:$v, ->offset:0, ->type:"f64") * $k)
    raw::store(->block:$out, ->offset:8, ->type:"f64", ->value:raw::load(->block:$v, ->offset:8, ->type:"f64") * $k)
    raw::store(->block:$out, ->offset:16, ->type:"f64", ->value:raw::load(->block:$v, ->offset:16, ->type:"f64") * $k)
}

def linear::vec3_dot($a $[raw::Block], $b $[raw::Block]) -> $[number] :: {
    return (raw::load(->block:$a, ->offset:0, ->type:"f64") * raw::load(->block:$b, ->offset:0, ->type:"f64")) + (raw::load(->block:$a, ->offset:8, ->type:"f64") * raw::load(->block:$b, ->offset:8, ->type:"f64")) + (raw::load(->block:$a, ->offset:16, ->type:"f64") * raw::load(->block:$b, ->offset:16, ->type:"f64"))
}

def linear::vec3_cross($out $[raw::Block], $a $[raw::Block], $b $[raw::Block]) :: {
    $lin_ax = raw::load(->block:$a, ->offset:0, ->type:"f64")
    $lin_ay = raw::load(->block:$a, ->offset:8, ->type:"f64")
    $lin_az = raw::load(->block:$a, ->offset:16, ->type:"f64")
    $lin_bx = raw::load(->block:$b, ->offset:0, ->type:"f64")
    $lin_by = raw::load(->block:$b, ->offset:8, ->type:"f64")
    $lin_bz = raw::load(->block:$b, ->offset:16, ->type:"f64")
    raw::store(->block:$out, ->offset:0, ->type:"f64", ->value:($lin_ay * $lin_bz) - ($lin_az * $lin_by))
    raw::store(->block:$out, ->offset:8, ->type:"f64", ->value:($lin_az * $lin_bx) - ($lin_ax * $lin_bz))
    raw::store(->block:$out, ->offset:16, ->type:"f64", ->value:($lin_ax * $lin_by) - ($lin_ay * $lin_bx))
}

def linear::vec3_length($v $[raw::Block]) -> $[number] :: {
    return calc::sqrt(->value:linear::vec3_dot($v, $v))
}

def linear::vec3_normalize($out $[raw::Block], $v $[raw::Block]) :: {
    $lin_len = linear::vec3_length($v)
    if $lin_len == 0 :: {
        raw::store(->block:$out, ->offset:0, ->type:"f64", ->value:0)
        raw::store(->block:$out, ->offset:8, ->type:"f64", ->value:0)
        raw::store(->block:$out, ->offset:16, ->type:"f64", ->value:0)
        return
    }
    raw::store(->block:$out, ->offset:0, ->type:"f64", ->value:raw::load(->block:$v, ->offset:0, ->type:"f64") / $lin_len)
    raw::store(->block:$out, ->offset:8, ->type:"f64", ->value:raw::load(->block:$v, ->offset:8, ->type:"f64") / $lin_len)
    raw::store(->block:$out, ->offset:16, ->type:"f64", ->value:raw::load(->block:$v, ->offset:16, ->type:"f64") / $lin_len)
}

def linear::vec3_lerp($out $[raw::Block], $a $[raw::Block], $b $[raw::Block], $t $[number]) :: {
    raw::store(->block:$out, ->offset:0, ->type:"f64", ->value:calc::lerp(->from:raw::load(->block:$a, ->offset:0, ->type:"f64"), ->to:raw::load(->block:$b, ->offset:0, ->type:"f64"), ->t:$t))
    raw::store(->block:$out, ->offset:8, ->type:"f64", ->value:calc::lerp(->from:raw::load(->block:$a, ->offset:8, ->type:"f64"), ->to:raw::load(->block:$b, ->offset:8, ->type:"f64"), ->t:$t))
    raw::store(->block:$out, ->offset:16, ->type:"f64", ->value:calc::lerp(->from:raw::load(->block:$a, ->offset:16, ->type:"f64"), ->to:raw::load(->block:$b, ->offset:16, ->type:"f64"), ->t:$t))
}

def linear::vec3_distance($a $[raw::Block], $b $[raw::Block]) -> $[number] :: {
    $lin_d $[raw::Block] >> raw::alloc(->bytes:24)
    linear::vec3_sub($lin_d, $a, $b)
    $lin_len = linear::vec3_length($lin_d)
    raw::free(move $lin_d)
    return $lin_len
}

def linear::mat4_get($m $[raw::Block], $row $[number], $col $[number]) -> $[number] :: {
    if $row < 0 or $row > 3 or $col < 0 or $col > 3 :: {
        return calc::nan()
    }
    return raw::load(->block:$m, ->offset:(($col * 4) + $row) * 8, ->type:"f64")
}

def linear::mat4_set($m $[raw::Block], $row $[number], $col $[number], $value $[number]) :: {
    raw::store(->block:$m, ->offset:(($col * 4) + $row) * 8, ->type:"f64", ->value:$value)
}

def linear::mat4_zero($m $[raw::Block]) :: {
    raw::fill(->block:$m, ->offset:0, ->length:128, ->value:0)
}

def linear::mat4_identity($m $[raw::Block]) :: {
    raw::fill(->block:$m, ->offset:0, ->length:128, ->value:0)
    $lin_i = 0
    while $lin_i < 4 :: {
        linear::mat4_set($m, $lin_i, $lin_i, 1)
        $lin_i++
    }
}

def linear::mat4_copy($out $[raw::Block], $m $[raw::Block]) :: {
    raw::copy(->from:$m, ->from_offset:0, ->to:$out, ->to_offset:0, ->length:128)
}

def linear::mat4_mul($out $[raw::Block], $a $[raw::Block], $b $[raw::Block]) :: {
    $lin_t $[raw::Block] >> raw::alloc(->bytes:128)
    $lin_col = 0
    while $lin_col < 4 :: {
        $lin_row = 0
        while $lin_row < 4 :: {
            $lin_sum = 0
            $lin_k = 0
            while $lin_k < 4 :: {
                $lin_sum += linear::mat4_get($a, $lin_row, $lin_k) * linear::mat4_get($b, $lin_k, $lin_col)
                $lin_k++
            }
            linear::mat4_set($lin_t, $lin_row, $lin_col, $lin_sum)
            $lin_row++
        }
        $lin_col++
    }
    raw::copy(->from:$lin_t, ->from_offset:0, ->to:$out, ->to_offset:0, ->length:128)
    raw::free(move $lin_t)
}

def linear::mat4_transpose($out $[raw::Block], $m $[raw::Block]) :: {
    $lin_t $[raw::Block] >> raw::alloc(->bytes:128)
    $lin_col = 0
    while $lin_col < 4 :: {
        $lin_row = 0
        while $lin_row < 4 :: {
            linear::mat4_set($lin_t, $lin_col, $lin_row, linear::mat4_get($m, $lin_row, $lin_col))
            $lin_row++
        }
        $lin_col++
    }
    raw::copy(->from:$lin_t, ->from_offset:0, ->to:$out, ->to_offset:0, ->length:128)
    raw::free(move $lin_t)
}

def linear::mat4_translation($m $[raw::Block], $x $[number], $y $[number], $z $[number]) :: {
    linear::mat4_identity($m)
    linear::mat4_set($m, 0, 3, $x)
    linear::mat4_set($m, 1, 3, $y)
    linear::mat4_set($m, 2, 3, $z)
}

def linear::mat4_scaling($m $[raw::Block], $x $[number], $y $[number], $z $[number]) :: {
    linear::mat4_identity($m)
    linear::mat4_set($m, 0, 0, $x)
    linear::mat4_set($m, 1, 1, $y)
    linear::mat4_set($m, 2, 2, $z)
}

def linear::mat4_rotation_x($m $[raw::Block], $radians $[number]) :: {
    $lin_c = calc::cos(->value:$radians)
    $lin_s = calc::sin(->value:$radians)
    linear::mat4_identity($m)
    linear::mat4_set($m, 1, 1, $lin_c)
    linear::mat4_set($m, 1, 2, 0 - $lin_s)
    linear::mat4_set($m, 2, 1, $lin_s)
    linear::mat4_set($m, 2, 2, $lin_c)
}

def linear::mat4_rotation_y($m $[raw::Block], $radians $[number]) :: {
    $lin_c = calc::cos(->value:$radians)
    $lin_s = calc::sin(->value:$radians)
    linear::mat4_identity($m)
    linear::mat4_set($m, 2, 2, $lin_c)
    linear::mat4_set($m, 2, 0, 0 - $lin_s)
    linear::mat4_set($m, 0, 2, $lin_s)
    linear::mat4_set($m, 0, 0, $lin_c)
}

def linear::mat4_rotation_z($m $[raw::Block], $radians $[number]) :: {
    $lin_c = calc::cos(->value:$radians)
    $lin_s = calc::sin(->value:$radians)
    linear::mat4_identity($m)
    linear::mat4_set($m, 0, 0, $lin_c)
    linear::mat4_set($m, 0, 1, 0 - $lin_s)
    linear::mat4_set($m, 1, 0, $lin_s)
    linear::mat4_set($m, 1, 1, $lin_c)
}

def linear::mat4_perspective($m $[raw::Block], $fov_y $[number], $aspect $[number], $near $[number], $far $[number]) :: {
    $lin_f = 1 / calc::tan(->value:$fov_y / 2)
    linear::mat4_zero($m)
    linear::mat4_set($m, 0, 0, $lin_f / $aspect)
    linear::mat4_set($m, 1, 1, $lin_f)
    linear::mat4_set($m, 2, 2, ($far + $near) / ($near - $far))
    linear::mat4_set($m, 2, 3, (2 * $far * $near) / ($near - $far))
    linear::mat4_set($m, 3, 2, 0 - 1)
}

def linear::det3($v $[raw::Block]) -> $[number] :: {
    $lin_m00 = raw::load(->block:$v, ->offset:0, ->type:"f64")
    $lin_m10 = raw::load(->block:$v, ->offset:8, ->type:"f64")
    $lin_m20 = raw::load(->block:$v, ->offset:16, ->type:"f64")
    $lin_m01 = raw::load(->block:$v, ->offset:24, ->type:"f64")
    $lin_m11 = raw::load(->block:$v, ->offset:32, ->type:"f64")
    $lin_m21 = raw::load(->block:$v, ->offset:40, ->type:"f64")
    $lin_m02 = raw::load(->block:$v, ->offset:48, ->type:"f64")
    $lin_m12 = raw::load(->block:$v, ->offset:56, ->type:"f64")
    $lin_m22 = raw::load(->block:$v, ->offset:64, ->type:"f64")
    return ($lin_m00 * (($lin_m11 * $lin_m22) - ($lin_m12 * $lin_m21))) - ($lin_m01 * (($lin_m10 * $lin_m22) - ($lin_m12 * $lin_m20))) + ($lin_m02 * (($lin_m10 * $lin_m21) - ($lin_m11 * $lin_m20)))
}

def linear::mat4_cofactor($m $[raw::Block], $row $[number], $col $[number]) -> $[number] :: {
    $lin_v $[raw::Block] >> raw::alloc(->bytes:72)
    $lin_n = 0
    $lin_c = 0
    while $lin_c < 4 :: {
        if not ($lin_c == $col) :: {
            $lin_r = 0
            while $lin_r < 4 :: {
                if not ($lin_r == $row) :: {
                    raw::store(->block:$lin_v, ->offset:$lin_n * 8, ->type:"f64", ->value:linear::mat4_get($m, $lin_r, $lin_c))
                    $lin_n++
                }
                $lin_r++
            }
        }
        $lin_c++
    }
    $lin_minor = linear::det3($lin_v)
    raw::free(move $lin_v)
    if ($row + $col) % 2 == 1 :: {
        return 0 - $lin_minor
    }
    return $lin_minor
}

def linear::mat4_determinant($m $[raw::Block]) -> $[number] :: {
    $lin_total = 0
    $lin_col = 0
    while $lin_col < 4 :: {
        $lin_total += linear::mat4_cofactor($m, 0, $lin_col) * linear::mat4_get($m, 0, $lin_col)
        $lin_col++
    }
    return $lin_total
}

def linear::mat4_inverse($out $[raw::Block], $m $[raw::Block]) -> $[bool] :: {
    $lin_det = linear::mat4_determinant($m)
    if calc::abs(->value:$lin_det) < 0.000000000001 :: {
        return false
    }
    $lin_t $[raw::Block] >> raw::alloc(->bytes:128)
    $lin_row = 0
    while $lin_row < 4 :: {
        $lin_col = 0
        while $lin_col < 4 :: {
            linear::mat4_set($lin_t, $lin_row, $lin_col, linear::mat4_cofactor($m, $lin_col, $lin_row) / $lin_det)
            $lin_col++
        }
        $lin_row++
    }
    raw::copy(->from:$lin_t, ->from_offset:0, ->to:$out, ->to_offset:0, ->length:128)
    raw::free(move $lin_t)
    return true
}

def linear::mat4_transform_point($out $[raw::Block], $m $[raw::Block], $p $[raw::Block]) :: {
    $lin_x = raw::load(->block:$p, ->offset:0, ->type:"f64")
    $lin_y = raw::load(->block:$p, ->offset:8, ->type:"f64")
    $lin_z = raw::load(->block:$p, ->offset:16, ->type:"f64")
    $lin_w = (linear::mat4_get($m, 3, 0) * $lin_x) + (linear::mat4_get($m, 3, 1) * $lin_y) + (linear::mat4_get($m, 3, 2) * $lin_z) + linear::mat4_get($m, 3, 3)
    if $lin_w == 0 :: {
        $lin_w = 1
    }
    $lin_rx = ((linear::mat4_get($m, 0, 0) * $lin_x) + (linear::mat4_get($m, 0, 1) * $lin_y) + (linear::mat4_get($m, 0, 2) * $lin_z) + linear::mat4_get($m, 0, 3)) / $lin_w
    $lin_ry = ((linear::mat4_get($m, 1, 0) * $lin_x) + (linear::mat4_get($m, 1, 1) * $lin_y) + (linear::mat4_get($m, 1, 2) * $lin_z) + linear::mat4_get($m, 1, 3)) / $lin_w
    $lin_rz = ((linear::mat4_get($m, 2, 0) * $lin_x) + (linear::mat4_get($m, 2, 1) * $lin_y) + (linear::mat4_get($m, 2, 2) * $lin_z) + linear::mat4_get($m, 2, 3)) / $lin_w
    raw::store(->block:$out, ->offset:0, ->type:"f64", ->value:$lin_rx)
    raw::store(->block:$out, ->offset:8, ->type:"f64", ->value:$lin_ry)
    raw::store(->block:$out, ->offset:16, ->type:"f64", ->value:$lin_rz)
}

def linear::f4($x $[number], $y $[number], $z $[number], $w $[number]) -> $[f32x4] :: {
    return simd::f32x4(->x:$x, ->y:$y, ->z:$z, ->w:$w)
}

def linear::f3($x $[number], $y $[number], $z $[number]) -> $[f32x4] :: {
    return simd::f32x4(->x:$x, ->y:$y, ->z:$z, ->w:0)
}

def linear::f4_splat($k $[number]) -> $[f32x4] :: {
    return simd::splat_f32x4(->value:$k)
}

def linear::f4_x($v $[f32x4]) -> $[number] :: {
    return simd::lane(->vector:$v, ->index:0)
}

def linear::f4_y($v $[f32x4]) -> $[number] :: {
    return simd::lane(->vector:$v, ->index:1)
}

def linear::f4_z($v $[f32x4]) -> $[number] :: {
    return simd::lane(->vector:$v, ->index:2)
}

def linear::f4_w($v $[f32x4]) -> $[number] :: {
    return simd::lane(->vector:$v, ->index:3)
}

def linear::f4_dot($a $[f32x4], $b $[f32x4]) -> $[number] :: {
    return simd::dot(->a:$a, ->b:$b)
}

def linear::f3_dot($a $[f32x4], $b $[f32x4]) -> $[number] :: {
    return simd::dot(->a:simd::with_lane(->vector:$a, ->index:3, ->value:0), ->b:simd::with_lane(->vector:$b, ->index:3, ->value:0))
}

def linear::f3_cross($a $[f32x4], $b $[f32x4]) -> $[f32x4] :: {
    return simd::shuffle(->vector:$a, ->mask:201) * simd::shuffle(->vector:$b, ->mask:210) - simd::shuffle(->vector:$a, ->mask:210) * simd::shuffle(->vector:$b, ->mask:201)
}

def linear::f3_length($v $[f32x4]) -> $[number] :: {
    return calc::sqrt(->value:linear::f3_dot($v, $v))
}

def linear::f4_length($v $[f32x4]) -> $[number] :: {
    return calc::sqrt(->value:simd::dot(->a:$v, ->b:$v))
}

def linear::f3_normalize($v $[f32x4]) -> $[f32x4] :: {
    $lin_len = linear::f3_length($v)
    if $lin_len == 0 :: {
        return simd::splat_f32x4(->value:0)
    }
    return simd::with_lane(->vector:$v / $lin_len, ->index:3, ->value:0)
}

def linear::f4_lerp($a $[f32x4], $b $[f32x4], $t $[number]) -> $[f32x4] :: {
    return $a + ($b - $a) * $t
}

def linear::m4_mul_vec($c0 $[f32x4], $c1 $[f32x4], $c2 $[f32x4], $c3 $[f32x4], $v $[f32x4]) -> $[f32x4] :: {
    return $c0 * simd::shuffle(->vector:$v, ->mask:0) + $c1 * simd::shuffle(->vector:$v, ->mask:85) + $c2 * simd::shuffle(->vector:$v, ->mask:170) + $c3 * simd::shuffle(->vector:$v, ->mask:255)
}

def linear::m4f_bytes() -> $[number] :: {
    return 64
}

def linear::m4f_load($m $[raw::Block], $column $[number]) -> $[f32x4] :: {
    return simd::load_f32x4(->block:$m, ->offset:$column * 16)
}

def linear::m4f_store($m $[raw::Block], $column $[number], $v $[f32x4]) :: {
    simd::store(->block:$m, ->offset:$column * 16, ->vector:$v)
}

def linear::m4f_identity($m $[raw::Block]) :: {
    linear::m4f_store($m, 0, simd::f32x4(->x:1, ->y:0, ->z:0, ->w:0))
    linear::m4f_store($m, 1, simd::f32x4(->x:0, ->y:1, ->z:0, ->w:0))
    linear::m4f_store($m, 2, simd::f32x4(->x:0, ->y:0, ->z:1, ->w:0))
    linear::m4f_store($m, 3, simd::f32x4(->x:0, ->y:0, ->z:0, ->w:1))
}

def linear::m4f_mul($out $[raw::Block], $a $[raw::Block], $b $[raw::Block]) :: {
    $lin_a0 = linear::m4f_load($a, 0)
    $lin_a1 = linear::m4f_load($a, 1)
    $lin_a2 = linear::m4f_load($a, 2)
    $lin_a3 = linear::m4f_load($a, 3)
    $lin_j = 0
    while $lin_j < 4 :: {
        $lin_col = linear::m4f_load($b, $lin_j)
        linear::m4f_store($out, $lin_j, linear::m4_mul_vec($lin_a0, $lin_a1, $lin_a2, $lin_a3, $lin_col))
        $lin_j++
    }
}

def linear::m4f_mul_vec($m $[raw::Block], $v $[f32x4]) -> $[f32x4] :: {
    return linear::m4_mul_vec(linear::m4f_load($m, 0), linear::m4f_load($m, 1), linear::m4f_load($m, 2), linear::m4f_load($m, 3), $v)
}

def linear::axpy_f32($y $[raw::Block], $x $[raw::Block], $k $[number], $count $[number]) :: {
    $lin_i = 0
    $lin_k = simd::splat_f32x4(->value:$k)
    while $lin_i + 4 <= $count :: {
        $lin_o = $lin_i * 4
        simd::store(->block:$y, ->offset:$lin_o, ->vector:simd::load_f32x4(->block:$y, ->offset:$lin_o) + simd::load_f32x4(->block:$x, ->offset:$lin_o) * $lin_k)
        $lin_i += 4
    }
    while $lin_i < $count :: {
        $lin_o = $lin_i * 4
        raw::store(->block:$y, ->offset:$lin_o, ->type:"f32", ->value:raw::load(->block:$y, ->offset:$lin_o, ->type:"f32") + raw::load(->block:$x, ->offset:$lin_o, ->type:"f32") * $k)
        $lin_i += 1
    }
}

def linear::scale_f32($data $[raw::Block], $k $[number], $count $[number]) :: {
    $lin_i = 0
    $lin_k = simd::splat_f32x4(->value:$k)
    while $lin_i + 4 <= $count :: {
        $lin_o = $lin_i * 4
        simd::store(->block:$data, ->offset:$lin_o, ->vector:simd::load_f32x4(->block:$data, ->offset:$lin_o) * $lin_k)
        $lin_i += 4
    }
    while $lin_i < $count :: {
        $lin_o = $lin_i * 4
        raw::store(->block:$data, ->offset:$lin_o, ->type:"f32", ->value:raw::load(->block:$data, ->offset:$lin_o, ->type:"f32") * $k)
        $lin_i += 1
    }
}

def linear::sum_f32($data $[raw::Block], $count $[number]) -> $[number] :: {
    $lin_i = 0
    $lin_acc = simd::splat_f32x4(->value:0)
    while $lin_i + 4 <= $count :: {
        $lin_acc = $lin_acc + simd::load_f32x4(->block:$data, ->offset:$lin_i * 4)
        $lin_i += 4
    }
    $lin_total = simd::sum(->vector:$lin_acc)
    while $lin_i < $count :: {
        $lin_total += raw::load(->block:$data, ->offset:$lin_i * 4, ->type:"f32")
        $lin_i += 1
    }
    return $lin_total
}

def linear::dot_f32($a $[raw::Block], $b $[raw::Block], $count $[number]) -> $[number] :: {
    $lin_i = 0
    $lin_acc = simd::splat_f32x4(->value:0)
    while $lin_i + 4 <= $count :: {
        $lin_o = $lin_i * 4
        $lin_acc = $lin_acc + simd::load_f32x4(->block:$a, ->offset:$lin_o) * simd::load_f32x4(->block:$b, ->offset:$lin_o)
        $lin_i += 4
    }
    $lin_total = simd::sum(->vector:$lin_acc)
    while $lin_i < $count :: {
        $lin_o = $lin_i * 4
        $lin_total += raw::load(->block:$a, ->offset:$lin_o, ->type:"f32") * raw::load(->block:$b, ->offset:$lin_o, ->type:"f32")
        $lin_i += 1
    }
    return $lin_total
}

def linear::vec3_random_unit($out $[raw::Block], $gen $[rand::Gen]) :: {
    $lin_x = rand::normal(->gen:$gen)
    $lin_y = rand::normal(->gen:$gen)
    $lin_z = rand::normal(->gen:$gen)
    $lin_len = calc::sqrt(->value:$lin_x * $lin_x + $lin_y * $lin_y + $lin_z * $lin_z)
    if $lin_len == 0 :: {
        linear::vec3_set($out, 1, 0, 0)
        return
    }
    linear::vec3_set($out, $lin_x / $lin_len, $lin_y / $lin_len, $lin_z / $lin_len)
}
