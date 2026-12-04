def clock($name, $tick) :
    while true :
        print($name, $now)
        %bind : wait($tick)
    end
end

def late($text) :
    %bind : wait(1)
    print($text, $now)
end

%lint : clock("fast", 0.5)
%lint : clock("slow", 1)
%lint : late("Hello, World!")
%crate : run(2)
