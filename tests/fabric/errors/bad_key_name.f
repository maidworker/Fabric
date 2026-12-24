$d $[ink::Window] >> ink::open(->title:"x")
eng::post(->window:$d, ->kind:"key", ->key:"spacebar")
^ expect-runtime-error: unknown key name
