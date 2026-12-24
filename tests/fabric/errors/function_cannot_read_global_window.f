$d $[ink::Window] >> ink::open(->title:"x")
def f() :: {
    return ink::width($d)
}
^ expect-error: E0610
