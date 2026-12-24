@entry
def kmain() :: {
    $l $[list::List] >> list::new()
    list::free(->list:move $l)
}
