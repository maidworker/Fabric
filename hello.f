def hello($text) :
    %bind : wait(1)
    print($text, $now)
end

$msg $[string] == "Hello, World!"
%lint : $msg >t, 1
%lint : hello($msg)
%crate : run()
%crate : $msg <t, 0
%maid : $msg.State ~ 0 :: clean($msg)
