.globl add_three
add_three:
    movsd three(%rip), %xmm1
    addsd %xmm1, %xmm0
    ret
.section .rodata
three: .double 3.0
