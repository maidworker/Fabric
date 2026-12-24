^ Window geometry operations shared by the FOS desktop and Fabric runtime.
^ Window is the C-compatible 56-byte FOS Window record.

@export("fabric_wm_drag")
@unsafe
def fos::wm_drag($window $[raw::Block], $arguments $[raw::Block]) :: {
    $mouse_x = raw::load(->block:$arguments, ->offset:0, ->type:"i32")
    $mouse_y = raw::load(->block:$arguments, ->offset:4, ->type:"i32")
    $drag_x = raw::load(->block:$arguments, ->offset:8, ->type:"i32")
    $drag_y = raw::load(->block:$arguments, ->offset:12, ->type:"i32")
    $work_y = raw::load(->block:$arguments, ->offset:16, ->type:"i32")
    $work_height = raw::load(->block:$arguments, ->offset:20, ->type:"i32")
    $x = $mouse_x - $drag_x
    $y = $mouse_y - $drag_y
    if $y < $work_y :: {
        $y = $work_y
    }
    $bottom = $work_y + $work_height - 34
    if $y > $bottom :: {
        $y = $bottom
    }
    raw::store(->block:$window, ->offset:4, ->type:"i32", ->value:$x)
    raw::store(->block:$window, ->offset:8, ->type:"i32", ->value:$y)
}

@export("fabric_wm_resize")
@unsafe
def fos::wm_resize($window $[raw::Block], $arguments $[raw::Block]) :: {
    $origin_x = raw::load(->block:$arguments, ->offset:0, ->type:"i32")
    $origin_y = raw::load(->block:$arguments, ->offset:4, ->type:"i32")
    $origin_width = raw::load(->block:$arguments, ->offset:8, ->type:"i32")
    $origin_height = raw::load(->block:$arguments, ->offset:12, ->type:"i32")
    $delta_x = raw::load(->block:$arguments, ->offset:16, ->type:"i32")
    $delta_y = raw::load(->block:$arguments, ->offset:20, ->type:"i32")
    $zones = raw::load(->block:$arguments, ->offset:24, ->type:"i32")
    $minimum_width = raw::load(->block:$arguments, ->offset:28, ->type:"i32")
    $minimum_height = raw::load(->block:$arguments, ->offset:32, ->type:"i32")
    $x = $origin_x
    $y = $origin_y
    $width = $origin_width
    $height = $origin_height
    if $zones % 2 >= 1 :: {
        $width = $origin_width - $delta_x
        if $width < $minimum_width :: {
            $width = $minimum_width
        }
        $x = $origin_x + $origin_width - $width
    }
    if $zones % 4 >= 2 :: {
        $width = $origin_width + $delta_x
        if $width < $minimum_width :: {
            $width = $minimum_width
        }
    }
    if $zones % 8 >= 4 :: {
        $height = $origin_height - $delta_y
        if $height < $minimum_height :: {
            $height = $minimum_height
        }
        $y = $origin_y + $origin_height - $height
    }
    if $zones % 16 >= 8 :: {
        $height = $origin_height + $delta_y
        if $height < $minimum_height :: {
            $height = $minimum_height
        }
    }
    raw::store(->block:$window, ->offset:4, ->type:"i32", ->value:$x)
    raw::store(->block:$window, ->offset:8, ->type:"i32", ->value:$y)
    raw::store(->block:$window, ->offset:12, ->type:"i32", ->value:$width)
    raw::store(->block:$window, ->offset:16, ->type:"i32", ->value:$height)
}

@export("fabric_wm_find_app")
@unsafe
def fos::wm_find_app($windows $[raw::Block], $app $[number]) -> $[number] :: {
    $index = 0
    while $index < 12 :: {
        $offset = $index * 56
        $window_app = raw::load(->block:$windows, ->offset:$offset, ->type:"i32")
        $open_offset = $offset + 20
        $open = raw::load(->block:$windows, ->offset:$open_offset, ->type:"i32")
        if $open !~ 0 and $window_app == $app :: {
            return $index
        }
        $index += 1
    }
    return -1
}

@export("fabric_wm_resize_zone")
@unsafe
def fos::wm_resize_zone($window $[raw::Block], $x $[number], $y $[number]) -> $[number] :: {
    $maximized = raw::load(->block:$window, ->offset:28, ->type:"i32")
    if $maximized !~ 0 :: {
        return 0
    }
    $left = raw::load(->block:$window, ->offset:4, ->type:"i32")
    $top = raw::load(->block:$window, ->offset:8, ->type:"i32")
    $width = raw::load(->block:$window, ->offset:12, ->type:"i32")
    $height = raw::load(->block:$window, ->offset:16, ->type:"i32")
    $zone = 0
    if $x < $left + 6 :: {
        $zone += 1
    }
    if $x >= $left + $width - 6 :: {
        $zone += 2
    }
    if $y < $top + 6 :: {
        $zone += 4
    }
    if $y >= $top + $height - 6 :: {
        $zone += 8
    }
    return $zone
}

^ Window-stack and focus state. The desktop retains damage tracking and presentation.
@export("fabric_wm_z_remove")
@unsafe
def fos::wm_z_remove($order $[raw::Block], $count_ptr $[raw::Block], $index $[number]) :: {
    $count = raw::load(->block:$count_ptr, ->offset:0, ->type:"i32")
    $position = 0
    while $position < $count :: {
        if raw::load(->block:$order, ->offset:$position * 4, ->type:"i32") == $index :: {
            $next = $position
            while $next + 1 < $count :: {
                $value = raw::load(->block:$order, ->offset:($next + 1) * 4, ->type:"i32")
                raw::store(->block:$order, ->offset:$next * 4, ->type:"i32", ->value:$value)
                $next += 1
            }
            $count -= 1
            raw::store(->block:$count_ptr, ->offset:0, ->type:"i32", ->value:$count)
            return
        }
        $position += 1
    }
}

@export("fabric_wm_raise")
@unsafe
def fos::wm_raise($order $[raw::Block], $count_ptr $[raw::Block], $active_ptr $[raw::Block], $windows $[raw::Block], $index $[number]) :: {
    if $index < 0 or $index >= 12 :: {
        return
    }
    $window_offset = $index * 56
    if raw::load(->block:$windows, ->offset:$window_offset + 20, ->type:"i32") == 0 :: {
        return
    }
    fos::wm_z_remove($order, $count_ptr, $index)
    $count = raw::load(->block:$count_ptr, ->offset:0, ->type:"i32")
    if $count >= 12 :: {
        return
    }
    raw::store(->block:$order, ->offset:$count * 4, ->type:"i32", ->value:$index)
    raw::store(->block:$count_ptr, ->offset:0, ->type:"i32", ->value:$count + 1)
    raw::store(->block:$windows, ->offset:$window_offset + 24, ->type:"i32", ->value:0)
    raw::store(->block:$active_ptr, ->offset:0, ->type:"i32", ->value:$index)
}

@export("fabric_wm_deactivate_top")
@unsafe
def fos::wm_deactivate_top($order $[raw::Block], $count_ptr $[raw::Block], $active_ptr $[raw::Block], $windows $[raw::Block]) -> $[number] :: {
    $count = raw::load(->block:$count_ptr, ->offset:0, ->type:"i32")
    $active = -1
    $position = $count - 1
    while $position >= 0 :: {
        $index = raw::load(->block:$order, ->offset:$position * 4, ->type:"i32")
        if $index >= 0 and $index < 12 :: {
            $offset = $index * 56
            $open = raw::load(->block:$windows, ->offset:$offset + 20, ->type:"i32")
            $minimized = raw::load(->block:$windows, ->offset:$offset + 24, ->type:"i32")
            if $open !~ 0 and $minimized == 0 :: {
                $active = $index
                $position = -1
            }
        }
        $position -= 1
    }
    raw::store(->block:$active_ptr, ->offset:0, ->type:"i32", ->value:$active)
    return $active
}

@export("fabric_wm_focus_next")
@unsafe
def fos::wm_focus_next($order $[raw::Block], $count_ptr $[raw::Block], $windows $[raw::Block]) -> $[number] :: {
    $count = raw::load(->block:$count_ptr, ->offset:0, ->type:"i32")
    if $count < 2 :: {
        return -1
    }
    $position = 0
    while $position < $count :: {
        $index = raw::load(->block:$order, ->offset:$position * 4, ->type:"i32")
        if $index >= 0 and $index < 12 :: {
            $offset = $index * 56
            if raw::load(->block:$windows, ->offset:$offset + 20, ->type:"i32") !~ 0 :: {
                return $index
            }
        }
        $position += 1
    }
    return -1
}

@export("fabric_wm_close")
@unsafe
def fos::wm_close($window $[raw::Block]) :: {
    raw::store(->block:$window, ->offset:20, ->type:"i32", ->value:0)
}

@export("fabric_wm_minimize")
@unsafe
def fos::wm_minimize($window $[raw::Block]) :: {
    raw::store(->block:$window, ->offset:24, ->type:"i32", ->value:1)
}

@export("fabric_wm_toggle_maximize")
@unsafe
def fos::wm_toggle_maximize($window $[raw::Block], $work_area $[raw::Block]) :: {
    $maximized = raw::load(->block:$window, ->offset:28, ->type:"i32")
    if $maximized == 0 :: {
        $x = raw::load(->block:$window, ->offset:4, ->type:"i32")
        $y = raw::load(->block:$window, ->offset:8, ->type:"i32")
        $width = raw::load(->block:$window, ->offset:12, ->type:"i32")
        $height = raw::load(->block:$window, ->offset:16, ->type:"i32")
        raw::store(->block:$window, ->offset:32, ->type:"i32", ->value:$x)
        raw::store(->block:$window, ->offset:36, ->type:"i32", ->value:$y)
        raw::store(->block:$window, ->offset:40, ->type:"i32", ->value:$width)
        raw::store(->block:$window, ->offset:44, ->type:"i32", ->value:$height)
        raw::store(->block:$window, ->offset:4, ->type:"i32", ->value:raw::load(->block:$work_area, ->offset:0, ->type:"i32"))
        raw::store(->block:$window, ->offset:8, ->type:"i32", ->value:raw::load(->block:$work_area, ->offset:4, ->type:"i32"))
        raw::store(->block:$window, ->offset:12, ->type:"i32", ->value:raw::load(->block:$work_area, ->offset:8, ->type:"i32"))
        raw::store(->block:$window, ->offset:16, ->type:"i32", ->value:raw::load(->block:$work_area, ->offset:12, ->type:"i32"))
        raw::store(->block:$window, ->offset:28, ->type:"i32", ->value:1)
    } else :: {
        raw::store(->block:$window, ->offset:4, ->type:"i32", ->value:raw::load(->block:$window, ->offset:32, ->type:"i32"))
        raw::store(->block:$window, ->offset:8, ->type:"i32", ->value:raw::load(->block:$window, ->offset:36, ->type:"i32"))
        raw::store(->block:$window, ->offset:12, ->type:"i32", ->value:raw::load(->block:$window, ->offset:40, ->type:"i32"))
        raw::store(->block:$window, ->offset:16, ->type:"i32", ->value:raw::load(->block:$window, ->offset:44, ->type:"i32"))
        raw::store(->block:$window, ->offset:28, ->type:"i32", ->value:0)
    }
}

@export("fabric_wm_create_window")
@unsafe
def fos::wm_create_window($windows $[raw::Block], $work_area $[raw::Block], $app $[number], $default_width $[number], $default_height $[number], $opened $[number]) -> $[number] :: {
    $slot = -1
    $open_count = 0
    $index = 0
    while $index < 12 :: {
        $offset = $index * 56
        if raw::load(->block:$windows, ->offset:$offset + 20, ->type:"i32") == 0 :: {
            if $slot < 0 :: {
                $slot = $index
            }
        } else :: {
            $open_count += 1
        }
        $index += 1
    }
    if $slot < 0 :: {
        return -1
    }
    $area_x = raw::load(->block:$work_area, ->offset:0, ->type:"i32")
    $area_y = raw::load(->block:$work_area, ->offset:4, ->type:"i32")
    $area_width = raw::load(->block:$work_area, ->offset:8, ->type:"i32")
    $area_height = raw::load(->block:$work_area, ->offset:12, ->type:"i32")
    $width = $default_width
    $height = $default_height
    if $width > $area_width - 40 :: {
        $width = $area_width - 40
    }
    if $height > $area_height - 40 :: {
        $height = $area_height - 40
    }
    $x = $area_x + 90 + $open_count * 34
    $y = $area_y + 40 + $open_count * 30
    if $x + $width > $area_x + $area_width - 12 :: {
        $x = $area_x + 20
    }
    if $y + $height > $area_y + $area_height - 12 :: {
        $y = $area_y + 12
    }
    $offset = $slot * 56
    raw::store(->block:$windows, ->offset:$offset, ->type:"i32", ->value:$app)
    raw::store(->block:$windows, ->offset:$offset + 4, ->type:"i32", ->value:$x)
    raw::store(->block:$windows, ->offset:$offset + 8, ->type:"i32", ->value:$y)
    raw::store(->block:$windows, ->offset:$offset + 12, ->type:"i32", ->value:$width)
    raw::store(->block:$windows, ->offset:$offset + 16, ->type:"i32", ->value:$height)
    raw::store(->block:$windows, ->offset:$offset + 20, ->type:"i32", ->value:1)
    raw::store(->block:$windows, ->offset:$offset + 24, ->type:"i32", ->value:0)
    raw::store(->block:$windows, ->offset:$offset + 28, ->type:"i32", ->value:0)
    raw::store(->block:$windows, ->offset:$offset + 32, ->type:"i32", ->value:0)
    raw::store(->block:$windows, ->offset:$offset + 36, ->type:"i32", ->value:0)
    raw::store(->block:$windows, ->offset:$offset + 40, ->type:"i32", ->value:0)
    raw::store(->block:$windows, ->offset:$offset + 44, ->type:"i32", ->value:0)
    raw::store(->block:$windows, ->offset:$offset + 48, ->type:"u64", ->value:$opened)
    return $slot
}

@export("fabric_wm_window_at")
@unsafe
def fos::wm_window_at($order $[raw::Block], $count_ptr $[raw::Block], $windows $[raw::Block], $x $[number], $y $[number]) -> $[number] :: {
    $count = raw::load(->block:$count_ptr, ->offset:0, ->type:"i32")
    $position = $count - 1
    while $position >= 0 :: {
        $index = raw::load(->block:$order, ->offset:$position * 4, ->type:"i32")
        if $index >= 0 and $index < 12 :: {
            $offset = $index * 56
            $open = raw::load(->block:$windows, ->offset:$offset + 20, ->type:"i32")
            $minimized = raw::load(->block:$windows, ->offset:$offset + 24, ->type:"i32")
            if $open !~ 0 and $minimized == 0 :: {
                $left = raw::load(->block:$windows, ->offset:$offset + 4, ->type:"i32")
                $top = raw::load(->block:$windows, ->offset:$offset + 8, ->type:"i32")
                $width = raw::load(->block:$windows, ->offset:$offset + 12, ->type:"i32")
                $height = raw::load(->block:$windows, ->offset:$offset + 16, ->type:"i32")
                if raw::load(->block:$windows, ->offset:$offset + 28, ->type:"i32") == 0 :: {
                    $left -= 4
                    $top -= 4
                    $width += 8
                    $height += 8
                }
                if $x >= $left and $y >= $top and $x < $left + $width and $y < $top + $height :: {
                    return $index
                }
            }
        }
        $position -= 1
    }
    return -1
}
