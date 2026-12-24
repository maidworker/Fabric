^ Compiler smoke test for explicit capability-based output
$stdout $[io::Stdout] >> io::stdout()
$message $[string] = "Fabric toolchain ready\n"

emit $stdout {
    io::push($message)
}
