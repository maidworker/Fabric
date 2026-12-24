$d $[fs::Dir] >> fs::open(->path:".")
$e $[fs::Dir] >> $d
^ expect-error: E0631
