; Multiboot (v1) boot stub: enters the kernel in 64-bit long mode.
;   nasm -f elf64 boot.asm -o boot.o
; The stub identity-maps the first 4 GiB with 2 MiB pages, enables SSE/x87 and calls `_start`.
bits 32

extern _start
extern fabric_enable_sse
extern fabric_run_init
extern fabric_boot_info_cell

MB_MAGIC equ 0x1BADB002
MB_FLAGS equ 0x00000007

section .multiboot alloc noexec nowrite progbits
align 4
    dd MB_MAGIC
    dd MB_FLAGS
    dd -(MB_MAGIC + MB_FLAGS)
    dd 0, 0, 0, 0, 0
    dd 0, 800, 600, 32

section .text.boot alloc exec nowrite progbits
global fabric_boot
fabric_boot:
    cli
    mov esp, boot_stack_top
    mov edi, ebx
    ; PML4[0] -> PDPT, PDPT[0..3] -> four page directories
    mov eax, boot_pdpt
    or eax, 3
    mov [boot_pml4], eax
    xor ecx, ecx
.pdpt:
    mov eax, ecx
    shl eax, 12
    add eax, boot_pd
    or eax, 3
    mov [boot_pdpt + ecx*8], eax
    inc ecx
    cmp ecx, 4
    jb .pdpt
    xor ecx, ecx
.pd:
    mov eax, ecx
    shl eax, 21
    or eax, 0x83
    mov [boot_pd + ecx*8], eax
    inc ecx
    cmp ecx, 2048
    jb .pd
    mov eax, boot_pml4
    mov cr3, eax
    mov eax, cr4
    or eax, 0x20
    mov cr4, eax
    mov ecx, 0xC0000080
    rdmsr
    or eax, 0x100
    wrmsr
    mov eax, cr0
    or eax, 0x80000001
    mov cr0, eax
    lgdt [boot_gdt_ptr]
    jmp dword 0x08:boot_long

bits 64
boot_long:
    mov ax, 0x10
    mov ds, ax
    mov es, ax
    mov ss, ax
    xor eax, eax
    mov fs, ax
    mov gs, ax
    mov rsp, boot_stack_top
    mov edi, edi
    mov [fabric_boot_info_cell], rdi
    call fabric_enable_sse
    call fabric_run_init
    call _start
    cli
.halt:
    hlt
    jmp .halt

section .rodata.boot alloc noexec nowrite progbits
align 16
boot_gdt:
    dq 0
    dq 0x00AF9A000000FFFF
    dq 0x00CF92000000FFFF
boot_gdt_ptr:
    dw boot_gdt_ptr - boot_gdt - 1
    dd boot_gdt

section .bss.boot nobits alloc write noexec
align 4096
boot_pml4: resb 4096
boot_pdpt: resb 4096
boot_pd:   resb 4096 * 4
boot_stack: resb 65536
boot_stack_top:
