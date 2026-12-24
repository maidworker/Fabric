^ Explicit, capability-based output. No implicit conversion or newline.
$stdout $[io::Stdout] >> io::stdout()
$message $[string] = "Hello, World!\n"

emit $stdout {
    io::push($message)
}
