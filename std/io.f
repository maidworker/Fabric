^ I/O capability primitives are compiler-provided.
^ io::stdout() acquires the process stdout capability.
^ io::push($serialized) is only legal inside emit $sink { ... }.
^ No println/print helpers, implicit conversions, or implicit newlines exist.
