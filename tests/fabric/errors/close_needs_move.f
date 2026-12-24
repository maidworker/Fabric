$d $[fs::Dir] >> fs::open(->path:".")
fs::close($d)
^ expect-error: E0632
