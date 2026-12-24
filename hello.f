$stdout $[io::Stdout] >> io::stdout()

$msg $[string] = "hi"
emit $stdout {
    io::push("Hello, wizard!\n")
    io::push($msg)
}
