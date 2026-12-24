; Fabric freestanding runtime: libm replacement (x87), memory builtins, privileged
; instruction intrinsics and interrupt stubs. Assembled with:
;   nasm -f elf64 rt.asm -o rt.o
; All Fabric numbers are f64: arguments arrive in xmm0..xmm2, results leave in xmm0.
bits 64
default rel

section .rodata
align 8
c_one:      dq 1.0
c_half:     dq 0.5
c_big:      dq 20000.0
c_nbig:     dq -20000.0
c_inf:      dq 0x7FF0000000000000
c_ninf:     dq 0xFFF0000000000000
c_expmax:   dq 709.782712893384
c_expmin:   dq -745.2
c_signmask: dq 0x8000000000000000
c_absmask:  dq 0x7FFFFFFFFFFFFFFF
c_third:    dq 0.3333333333333333
c_pi:       dq 3.141592653589793
c_thresh:   dq 20.0
c_nan:      dq 0x7FF8000000000000
c_tiny:     dq 1.0e-5
c_two:      dq 2.0

section .text

%macro EXPORT 1
global %1
%1:
%endmacro

; ---- memory builtins (Cranelift lowers large copies to these) ----------------
EXPORT memcpy
    mov rax, rdi
    mov rcx, rdx
    rep movsb
    ret
EXPORT memmove
    mov rax, rdi
    mov rcx, rdx
    cmp rdi, rsi
    jbe .forward
    lea r8, [rsi+rdx]
    cmp rdi, r8
    jae .forward
    std
    lea rdi, [rdi+rdx-1]
    lea rsi, [rsi+rdx-1]
    rep movsb
    cld
    ret
.forward:
    rep movsb
    ret
EXPORT memset
    mov r8, rdi
    mov eax, esi
    mov rcx, rdx
    rep stosb
    mov rax, r8
    ret
EXPORT memcmp
    xor eax, eax
    mov rcx, rdx
    test rcx, rcx
    jz .done
    repe cmpsb
    je .done
    movzx eax, byte [rdi-1]
    movzx ecx, byte [rsi-1]
    sub eax, ecx
.done:
    ret
global bcmp
bcmp equ memcmp

; ---- x87 helpers --------------------------------------------------------------
; load xmm%1 into st0 through the scratch slot at [rsp+%2]
%macro LDX 2
    movsd [rsp+%2], xmm%1
    fld qword [rsp+%2]
%endmacro

EXPORT fabric_fmod
    sub rsp, 24
    LDX 1, 0
    LDX 0, 0
.again:
    fprem
    fnstsw ax
    test ah, 4
    jnz .again
    fstp qword [rsp]
    fstp st0
    movsd xmm0, [rsp]
    add rsp, 24
    ret

EXPORT fabric_sin
    sub rsp, 24
    LDX 0, 0
    fsin
    fnstsw ax
    test ah, 4
    jz .done
    fldpi
    fadd st0, st0
    fxch
.reduce:
    fprem1
    fnstsw ax
    test ah, 4
    jnz .reduce
    fstp st1
    fsin
.done:
    fstp qword [rsp]
    movsd xmm0, [rsp]
    add rsp, 24
    ret

EXPORT fabric_cos
    sub rsp, 24
    LDX 0, 0
    fcos
    fnstsw ax
    test ah, 4
    jz .done
    fldpi
    fadd st0, st0
    fxch
.reduce:
    fprem1
    fnstsw ax
    test ah, 4
    jnz .reduce
    fstp st1
    fcos
.done:
    fstp qword [rsp]
    movsd xmm0, [rsp]
    add rsp, 24
    ret

EXPORT fabric_tan
    sub rsp, 24
    LDX 0, 0
    fptan
    fnstsw ax
    test ah, 4
    jz .done
    fldpi
    fadd st0, st0
    fxch
.reduce:
    fprem1
    fnstsw ax
    test ah, 4
    jnz .reduce
    fstp st1
    fptan
.done:
    fstp st0
    fstp qword [rsp]
    movsd xmm0, [rsp]
    add rsp, 24
    ret

EXPORT fabric_atan
    sub rsp, 24
    LDX 0, 0
    fld1
    fpatan
    fstp qword [rsp]
    movsd xmm0, [rsp]
    add rsp, 24
    ret

; atan2(y = xmm0, x = xmm1)
EXPORT fabric_atan2
    sub rsp, 24
    LDX 0, 0
    LDX 1, 0
    fpatan
    fstp qword [rsp]
    movsd xmm0, [rsp]
    add rsp, 24
    ret

EXPORT fabric_asin
    movapd xmm2, xmm0
    mulsd xmm2, xmm2
    movsd xmm1, [c_one]
    subsd xmm1, xmm2
    sqrtsd xmm1, xmm1
    jmp fabric_atan2

EXPORT fabric_acos
    movapd xmm1, xmm0
    movapd xmm2, xmm0
    mulsd xmm2, xmm2
    movsd xmm0, [c_one]
    subsd xmm0, xmm2
    sqrtsd xmm0, xmm0
    jmp fabric_atan2

; 2^st0 with range guards; leaves the result in st0
%macro POW2 0
    fld qword [c_big]
    fcomip st0, st1
    jp %%end
    jb %%over
    fld qword [c_nbig]
    fcomip st0, st1
    ja %%under
    fld st0
    frndint
    fxch
    fsub st0, st1
    f2xm1
    fld1
    faddp st1, st0
    fscale
    fstp st1
    jmp %%end
%%over:
    fstp st0
    fld qword [c_inf]
    jmp %%end
%%under:
    fstp st0
    fldz
%%end:
%endmacro

EXPORT fabric_exp
    sub rsp, 24
    LDX 0, 0
    fldl2e
    fmulp st1, st0
    POW2
    fstp qword [rsp]
    movsd xmm0, [rsp]
    add rsp, 24
    ret

EXPORT fabric_ln
    sub rsp, 24
    fldln2
    LDX 0, 0
    fyl2x
    fstp qword [rsp]
    movsd xmm0, [rsp]
    add rsp, 24
    ret

EXPORT fabric_log2
    sub rsp, 24
    fld1
    LDX 0, 0
    fyl2x
    fstp qword [rsp]
    movsd xmm0, [rsp]
    add rsp, 24
    ret

EXPORT fabric_log10
    sub rsp, 24
    fldlg2
    LDX 0, 0
    fyl2x
    fstp qword [rsp]
    movsd xmm0, [rsp]
    add rsp, 24
    ret

; pow(a = xmm0, b = xmm1), following the IEEE/Rust `powf` special cases
EXPORT fabric_pow
    sub rsp, 40
    movsd [rsp+8], xmm0
    movsd [rsp+16], xmm1
    ; pow(x, 0) = 1 and pow(1, y) = 1 even for NaN
    xorpd xmm2, xmm2
    ucomisd xmm1, xmm2
    jp .nan_check
    je .one
.nan_check:
    movsd xmm2, [c_one]
    ucomisd xmm0, xmm2
    jp .nans
    je .one
.nans:
    ucomisd xmm0, xmm0
    jp .return_nan
    ucomisd xmm1, xmm1
    jp .return_nan
    ; |x| == 1 with an infinite exponent gives 1
    movsd xmm3, [c_absmask]
    movapd xmm4, xmm0
    andpd xmm4, xmm3
    movsd xmm5, [c_one]
    ucomisd xmm4, xmm5
    jne .sign_handling
    movapd xmm4, xmm1
    andpd xmm4, xmm3
    movsd xmm5, [c_inf]
    ucomisd xmm4, xmm5
    je .one
.sign_handling:
    ; sign handling for negative bases
    xor r8d, r8d
    xorpd xmm2, xmm2
    ucomisd xmm0, xmm2
    ja .positive
    je .zero_base
    ; base < 0: only integer exponents are defined
    movsd xmm3, [c_absmask]
    movsd xmm6, [c_ninf]
    ucomisd xmm0, xmm6
    je .neg_inf_base
    movapd xmm4, xmm1
    andpd xmm4, xmm3
    roundsd xmm5, xmm4, 3
    ucomisd xmm4, xmm5
    jne .return_nan
    jp .return_nan
    ; the exponent is a whole number; odd iff its half is not whole (and it is finite)
    movsd xmm6, [c_inf]
    ucomisd xmm4, xmm6
    je .inf_exponent
    movsd xmm6, [c_half]
    mulsd xmm4, xmm6
    roundsd xmm5, xmm4, 3
    ucomisd xmm4, xmm5
    setne r8b
    jmp .magnitude
.inf_exponent:
    xor r8d, r8d
    jmp .magnitude
.neg_inf_base:
    ; (-inf)^y: infinite or zero, negative when y is an odd integer
    xor r8d, r8d
    movapd xmm4, xmm1
    andpd xmm4, xmm3
    movsd xmm6, [c_inf]
    ucomisd xmm4, xmm6
    je .neg_inf_result
    roundsd xmm5, xmm4, 3
    ucomisd xmm4, xmm5
    jne .neg_inf_result
    jp .neg_inf_result
    movsd xmm6, [c_half]
    mulsd xmm4, xmm6
    roundsd xmm5, xmm4, 3
    ucomisd xmm4, xmm5
    setne r8b
.neg_inf_result:
    xorpd xmm2, xmm2
    ucomisd xmm1, xmm2
    ja .neg_inf_big
    xorpd xmm0, xmm0
    jmp .neg_inf_sign
.neg_inf_big:
    movsd xmm0, [c_inf]
.neg_inf_sign:
    test r8d, r8d
    jz .done
    movsd xmm1, [c_signmask]
    xorpd xmm0, xmm1
    jmp .done
.zero_base:
    ; 0^y: +inf for y < 0, +0 for y > 0 (sign of zero kept for odd integer y)
    xorpd xmm2, xmm2
    ucomisd xmm1, xmm2
    ja .zero_positive
    movsd xmm0, [c_inf]
    jmp .done
.zero_positive:
    xorpd xmm0, xmm0
    jmp .done
.positive:
.magnitude:
    movsd xmm2, [c_absmask]
    andpd xmm0, xmm2
    movsd [rsp+8], xmm0
    fld qword [rsp+16]
    fld qword [rsp+8]
    fld1
    fxch
    fyl2x
    fmulp st1, st0
    POW2
    fstp qword [rsp]
    movsd xmm0, [rsp]
    test r8d, r8d
    jz .done
    movsd xmm1, [c_signmask]
    xorpd xmm0, xmm1
    jmp .done
.one:
    movsd xmm0, [c_one]
    jmp .done
.return_nan:
    movsd xmm0, [c_nan]
.done:
    add rsp, 40
    ret

EXPORT fabric_sinh
    sub rsp, 8
    movsd [rsp], xmm0
    movsd xmm1, [c_absmask]
    andpd xmm1, xmm0
    movsd xmm2, [c_tiny]
    ucomisd xmm1, xmm2
    jbe .small
    call fabric_exp
    movsd xmm1, [rsp]
    movsd [rsp], xmm0
    movapd xmm0, xmm1
    movsd xmm2, [c_signmask]
    xorpd xmm0, xmm2
    call fabric_exp
    movsd xmm1, [rsp]
    subsd xmm1, xmm0
    movsd xmm0, [c_half]
    mulsd xmm0, xmm1
    add rsp, 8
    ret
.small:
    movsd xmm0, [rsp]
    add rsp, 8
    ret

EXPORT fabric_cosh
    sub rsp, 8
    movsd [rsp], xmm0
    call fabric_exp
    movsd xmm1, [rsp]
    movsd [rsp], xmm0
    movapd xmm0, xmm1
    movsd xmm2, [c_signmask]
    xorpd xmm0, xmm2
    call fabric_exp
    movsd xmm1, [rsp]
    addsd xmm1, xmm0
    movsd xmm0, [c_half]
    mulsd xmm0, xmm1
    add rsp, 8
    ret

EXPORT fabric_tanh
    sub rsp, 8
    movsd [rsp], xmm0
    movsd xmm1, [c_absmask]
    andpd xmm1, xmm0
    movsd xmm2, [c_thresh]
    ucomisd xmm1, xmm2
    ja .saturated
    movsd xmm2, [c_tiny]
    ucomisd xmm1, xmm2
    jbe .small
    movsd xmm1, [c_two]
    mulsd xmm0, xmm1
    call fabric_exp
    movsd xmm1, [c_one]
    movapd xmm2, xmm0
    subsd xmm2, xmm1
    addsd xmm0, xmm1
    divsd xmm2, xmm0
    movapd xmm0, xmm2
    add rsp, 8
    ret
.saturated:
    movsd xmm0, [c_one]
    movsd xmm1, [rsp]
    movmskpd eax, xmm1
    test eax, 1
    jz .keep
    movsd xmm1, [c_signmask]
    xorpd xmm0, xmm1
.keep:
    add rsp, 8
    ret
.small:
    movsd xmm0, [rsp]
    add rsp, 8
    ret

EXPORT fabric_cbrt
    sub rsp, 8
    xorpd xmm1, xmm1
    ucomisd xmm0, xmm1
    jp .passthrough
    je .passthrough
    movsd [rsp], xmm0
    movsd xmm1, [c_absmask]
    andpd xmm0, xmm1
    call fabric_ln
    movsd xmm1, [c_third]
    mulsd xmm0, xmm1
    call fabric_exp
    movsd xmm1, [rsp]
    movmskpd eax, xmm1
    test eax, 1
    jz .done
    movsd xmm1, [c_signmask]
    xorpd xmm0, xmm1
.done:
    add rsp, 8
    ret
.passthrough:
    add rsp, 8
    ret

; round half away from zero
EXPORT fabric_round
    movapd xmm3, xmm0
    roundsd xmm1, xmm0, 3
    movapd xmm2, xmm0
    subsd xmm2, xmm1
    movsd xmm4, [c_absmask]
    andpd xmm2, xmm4
    movsd xmm5, [c_half]
    ucomisd xmm2, xmm5
    jb .done
    movsd xmm6, [c_one]
    movsd xmm7, [c_signmask]
    andpd xmm7, xmm3
    orpd xmm6, xmm7
    addsd xmm1, xmm6
.done:
    movapd xmm0, xmm1
    ret

EXPORT fabric_sign
    xorpd xmm1, xmm1
    ucomisd xmm0, xmm1
    jp .nan
    je .zero
    movsd xmm2, [c_one]
    movsd xmm3, [c_signmask]
    andpd xmm3, xmm0
    orpd xmm2, xmm3
    movapd xmm0, xmm2
    ret
.zero:
    xorpd xmm0, xmm0
.nan:
    ret

EXPORT fabric_hypot
    movsd xmm2, [c_absmask]
    andpd xmm0, xmm2
    andpd xmm1, xmm2
    movsd xmm3, [c_inf]
    ucomisd xmm0, xmm3
    jp .second
    je .inf
.second:
    ucomisd xmm1, xmm3
    jp .compute
    je .inf
.compute:
    mulsd xmm0, xmm0
    mulsd xmm1, xmm1
    addsd xmm0, xmm1
    sqrtsd xmm0, xmm0
    ret
.inf:
    movapd xmm0, xmm3
    ret

; ---- privileged instruction intrinsics (asm::*) --------------------------------
%macro TO_INT 2
    cvttsd2si %1, %2
%endmacro

EXPORT fabric_asm_cli
    cli
    ret
EXPORT fabric_asm_int3
    int3
    ret
EXPORT fabric_asm_sti
    sti
    ret
EXPORT fabric_asm_hlt
    hlt
    ret
EXPORT fabric_asm_pause
    pause
    ret
EXPORT fabric_asm_fence
    mfence
    ret
EXPORT fabric_asm_sfence
    sfence
    ret
EXPORT fabric_asm_lfence
    lfence
    ret
EXPORT fabric_asm_read_rsp
    lea rax, [rsp + 8]
    cvtsi2sd xmm0, rax
    ret
EXPORT fabric_asm_read_rflags
    pushfq
    pop rax
    cvtsi2sd xmm0, rax
    ret
%macro CPUID_REG 2
EXPORT fabric_asm_cpuid_%1
    push rbx
    cvttsd2si eax, xmm0
    cvttsd2si ecx, xmm1
    cpuid
    mov eax, %2
    cvtsi2sd xmm0, rax
    pop rbx
    ret
%endmacro
CPUID_REG eax, eax
CPUID_REG ebx, ebx
CPUID_REG ecx, ecx
CPUID_REG edx, edx
EXPORT fabric_asm_read_fs_base
    mov ecx, 0xC0000100
    rdmsr
    shl rdx, 32
    or rax, rdx
    cvtsi2sd xmm0, rax
    ret
EXPORT fabric_asm_read_gs_base
    mov ecx, 0xC0000101
    rdmsr
    shl rdx, 32
    or rax, rdx
    cvtsi2sd xmm0, rax
    ret
EXPORT fabric_asm_write_fs_base
    mov ecx, 0xC0000100
    cvttsd2si rax, xmm0
    mov rdx, rax
    shr rdx, 32
    wrmsr
    ret
EXPORT fabric_asm_write_gs_base
    mov ecx, 0xC0000101
    cvttsd2si rax, xmm0
    mov rdx, rax
    shr rdx, 32
    wrmsr
    ret
EXPORT fabric_asm_swapgs
    swapgs
    ret
EXPORT fabric_asm_inb
    cvttsd2si edx, xmm0
    xor eax, eax
    in al, dx
    cvtsi2sd xmm0, eax
    ret
EXPORT fabric_asm_inw
    cvttsd2si edx, xmm0
    xor eax, eax
    in ax, dx
    cvtsi2sd xmm0, eax
    ret
EXPORT fabric_asm_inl
    cvttsd2si edx, xmm0
    in eax, dx
    mov eax, eax
    cvtsi2sd xmm0, rax
    ret
EXPORT fabric_asm_outb
    cvttsd2si edx, xmm0
    cvttsd2si eax, xmm1
    out dx, al
    ret
EXPORT fabric_asm_outw
    cvttsd2si edx, xmm0
    cvttsd2si eax, xmm1
    out dx, ax
    ret
EXPORT fabric_asm_outl
    cvttsd2si edx, xmm0
    cvttsd2si rax, xmm1
    out dx, eax
    ret
EXPORT fabric_asm_read_cr0
    mov rax, cr0
    cvtsi2sd xmm0, rax
    ret
EXPORT fabric_asm_read_cr2
    mov rax, cr2
    cvtsi2sd xmm0, rax
    ret
EXPORT fabric_asm_read_cr3
    mov rax, cr3
    cvtsi2sd xmm0, rax
    ret
EXPORT fabric_asm_read_cr4
    mov rax, cr4
    cvtsi2sd xmm0, rax
    ret
EXPORT fabric_asm_write_cr0
    cvttsd2si rax, xmm0
    mov cr0, rax
    ret
EXPORT fabric_asm_write_cr3
    cvttsd2si rax, xmm0
    mov cr3, rax
    ret
EXPORT fabric_asm_write_cr4
    cvttsd2si rax, xmm0
    mov cr4, rax
    ret
EXPORT fabric_asm_invlpg
    cvttsd2si rax, xmm0
    invlpg [rax]
    ret
EXPORT fabric_asm_lgdt
    cvttsd2si rax, xmm0
    lgdt [rax]
    ret
EXPORT fabric_asm_lidt
    cvttsd2si rax, xmm0
    lidt [rax]
    ret
EXPORT fabric_asm_ltr
    cvttsd2si eax, xmm0
    ltr ax
    ret
EXPORT fabric_asm_rdmsr
    cvttsd2si ecx, xmm0
    rdmsr
    shl rdx, 32
    or rax, rdx
    cvtsi2sd xmm0, rax
    ret
EXPORT fabric_asm_wrmsr
    cvttsd2si ecx, xmm0
    cvttsd2si rax, xmm1
    mov rdx, rax
    shr rdx, 32
    wrmsr
    ret
EXPORT fabric_asm_rdtsc
    rdtsc
    shl rdx, 32
    or rax, rdx
    cvtsi2sd xmm0, rax
    ret
; reload the segment registers after lgdt: code selector in xmm0, data selector in xmm1
EXPORT fabric_asm_set_segments
    cvttsd2si eax, xmm0
    cvttsd2si edx, xmm1
    mov ds, dx
    mov es, dx
    mov ss, dx
    xor ecx, ecx
    mov fs, cx
    mov gs, cx
    pop rcx
    push rax
    push rcx
    retfq
EXPORT fabric_asm_boot_info
    cvtsi2sd xmm0, qword [fabric_boot_info_cell]
    ret
section .data
global fabric_boot_info_cell
fabric_boot_info_cell: dq 0
section .text
EXPORT fabric_asm_isr_stub
    cvttsd2si rax, xmm0
    shl rax, 4
    lea rdx, [fabric_isr_stubs]
    add rax, rdx
    cvtsi2sd xmm0, rax
    ret

; ---- CPU feature setup -------------------------------------------------------------
global fabric_enable_sse
fabric_enable_sse:
    mov rax, cr0
    and ax, 0xFFFB
    or ax, 0x2
    and eax, 0xFFFFFFDF
    or eax, 0x20
    mov cr0, rax
    mov rax, cr4
    or ax, 0x600
    mov cr4, rax
    fninit
    ldmxcsr [mxcsr_default]
    ret
section .rodata
align 4
mxcsr_default: dd 0x1F80
section .text

extern __init_array_start
extern __init_array_end
global fabric_run_init
fabric_run_init:
    push rbx
    lea rbx, [rel __init_array_start]
.next:
    lea rax, [rel __init_array_end]
    cmp rbx, rax
    jae .done
    call [rbx]
    add rbx, 8
    jmp .next
.done:
    pop rbx
    ret
global fabric_halt
fabric_halt:
    cli
.spin:
    hlt
    jmp .spin

; default panic handler: halts the processor
global fabric_default_panic
fabric_default_panic:
    jmp fabric_halt

; ---- interrupt stubs -----------------------------------------------------------------
; Each stub is 16 bytes: it pushes a dummy error code when the CPU does not, then the
; vector number, and jumps to the common entry.
extern fabric_isr_table

%macro ISR 1
align 16
%if (%1 == 8) || (%1 >= 10 && %1 <= 14) || (%1 == 17) || (%1 == 21) || (%1 == 29) || (%1 == 30)
    push qword %1
    jmp fabric_isr_common
%else
    push qword 0
    push qword %1
    jmp fabric_isr_common
%endif
%endmacro

section .text.isr
align 16
global fabric_isr_stubs
fabric_isr_stubs:
%assign vector 0
%rep 256
    ISR vector
%assign vector vector+1
%endrep

section .text
; Saved layout (low to high addresses): r15 r14 r13 r12 r11 r10 r9 r8 rbp rdi rsi rdx rcx rbx rax,
; vector, error code, rip, cs, rflags, rsp, ss. Handlers receive (vector, error, frame address).
fabric_isr_common:
    push rax
    push rbx
    push rcx
    push rdx
    push rsi
    push rdi
    push rbp
    push r8
    push r9
    push r10
    push r11
    push r12
    push r13
    push r14
    push r15
    mov rbp, rsp
    sub rsp, 528
    and rsp, -16
    fxsave [rsp]
    cld
    mov rax, [rbp+120]
    lea rdx, [fabric_isr_table]
    mov rax, [rdx+rax*8]
    test rax, rax
    jz fabric_halt
    cvtsi2sd xmm0, qword [rbp+120]
    cvtsi2sd xmm1, qword [rbp+128]
    cvtsi2sd xmm2, rbp
    call rax
    fxrstor [rsp]
    mov rsp, rbp
    pop r15
    pop r14
    pop r13
    pop r12
    pop r11
    pop r10
    pop r9
    pop r8
    pop rbp
    pop rdi
    pop rsi
    pop rdx
    pop rcx
    pop rbx
    pop rax
    add rsp, 16
    iretq
