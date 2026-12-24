$a = 1
$flag = true
if $flag :: {
    $b = move $a
}
$c = $a
^ expect-error: E0630
