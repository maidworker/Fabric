$stdout $[io::Stdout] >> io::stdout()
emit $stdout {
    brew::clear(->color:0)
}
^ expect-error: E0611
