* put io from fabric

$stdout $[io::Stdout] >> io::stdout()

def corner_sign($index $[number], $bit $[number]) -> $[number] :: {
    if raw::bit_get(->value:$index, ->bit:$bit) :: {
        return 1
    }
    return 0 - 1
}

def project_corner($table $[raw::Block], $index $[number], $pitch $[number], $yaw $[number]) :: {
    $px = corner_sign($index, 0)
    $py = corner_sign($index, 1)
    $pz = corner_sign($index, 2)

    $turned_x = ($px * calc::cos(->value:$yaw)) + ($pz * calc::sin(->value:$yaw))
    $turned_z = ($pz * calc::cos(->value:$yaw)) - ($px * calc::sin(->value:$yaw))
    $tilted_y = ($py * calc::cos(->value:$pitch)) - ($turned_z * calc::sin(->value:$pitch))
    $tilted_z = ($py * calc::sin(->value:$pitch)) + ($turned_z * calc::cos(->value:$pitch))

    $scale = 3 / ($tilted_z + 4)
    raw::store(->block:$table, ->offset:$index * 16, ->type:"f64", ->value:$turned_x * $scale)
    raw::store(->block:$table, ->offset:($index * 16) + 8, ->type:"f64", ->value:$tilted_y * $scale)
}

def corner_x($table $[raw::Block], $index $[number]) -> $[number] :: {
    return raw::load(->block:$table, ->offset:$index * 16, ->type:"f64")
}

def corner_y($table $[raw::Block], $index $[number]) -> $[number] :: {
    return raw::load(->block:$table, ->offset:($index * 16) + 8, ->type:"f64")
}

$screen $[raw::Block] >> raw::alloc(->bytes:128)

for $corner in 0 to 8 :: {
    project_corner($screen, $corner, 0.5, 0.75)
}

$edges = 0
for $first in 0 to 8 :: {
    for $second in $first + 1 to 8 :: {
        if raw::popcount(->value:raw::bit_xor(->a:$first, ->b:$second)) == 1 :: {
            $edges += 1
            emit $stdout {
                io::push(str::format("edge {}-{}: ({:.3}, {:.3}) to ({:.3}, {:.3})\n", $first, $second, corner_x($screen, $first), corner_y($screen, $first), corner_x($screen, $second), corner_y($screen, $second)))
            }
        }
    }
}

emit $stdout {
    io::push(str::format("{} corners, {} edges\n", 8, $edges))
}

raw::free(move $screen)

^ expect: edge 0-1: (-1.220, -0.737) to (0.066, -0.263)
^ expect: edge 0-2: (-1.220, -0.737) to (-0.956, 0.610)
^ expect: edge 0-4: (-1.220, -0.737) to (-0.032, -0.980)
^ expect: edge 1-3: (0.066, -0.263) to (0.046, 1.440)
^ expect: edge 1-5: (0.066, -0.263) to (1.190, -0.759)
^ expect: edge 2-3: (-0.956, 0.610) to (0.046, 1.440)
^ expect: edge 2-6: (-0.956, 0.610) to (-0.026, 0.105)
^ expect: edge 3-7: (0.046, 1.440) to (0.937, 0.566)
^ expect: edge 4-5: (-0.032, -0.980) to (1.190, -0.759)
^ expect: edge 4-6: (-0.032, -0.980) to (-0.026, 0.105)
^ expect: edge 5-7: (1.190, -0.759) to (0.937, 0.566)
^ expect: edge 6-7: (-0.026, 0.105) to (0.937, 0.566)
^ expect: 8 corners, 12 edges
