$msg $[string] == "Hello, World!"

%task : $msg >t, 1

def greet($text):
    %sync : yield(0.5)
    out $text, " @ ", $now
end

%task : greet($msg)
%sched : dispatch(1)
%sched : $msg <t, 0
%drop : release($msg)
