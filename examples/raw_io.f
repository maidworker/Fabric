^ Output through an explicitly acquired Sink capability.
$stdout $[io::Sink] >> io::stdout()
$message $[string] = "Fabric explicit output\n"

emit $stdout {
    io::push($message)
}
