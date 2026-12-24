$d $[ink::Window] >> ink::open(->title:"x")
ink::close(->window:move $d)
$n = ink::width($d)
^ expect-error: E0630
