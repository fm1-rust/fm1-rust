/* CPU1 ROM supervisor entry. Neither ROM stack is used for a memory access.
   Enter application Rust only after checking the live context and both banks. */
    .section .cpu1.text.stack,"ax",@progbits
    .globl fm1_cpu1_monitored_entry
fm1_cpu1_monitored_entry:
    cli
    r0 = cnum
    r1 = 1
    if (r0 != r1) goto .Lpark
    r0 = 0
    icfg = r0
    r1 = 0x01eef2d0           /* q32DSP(1)->EMU_CON */
    r2 = [r1+0]
    r3 = -9
    r2 = r2 & r3
    [r1+0] = r2
    csync
    r3 = [r1+0]
    r3 = r3 & 8
    if (r3 != 0) goto .Lreject
    r4 = fm1_cpu1_sstack_top
    r5 = fm1_cpu1_sstack_bottom
    r6 = __fm1_cpu1_stack_top
    r7 = __fm1_cpu1_stack_bottom
    sp = r4
    ssp = r4
    usp = r6
    [r1+8] = r4                /* SSP_H, SSP_L, USP_H, USP_L */
    [r1+12] = r5
    [r1+16] = r6
    [r1+20] = r7
    csync
    r0 = [r1+8]
    if (r0 != r4) goto .Lreject
    r0 = [r1+12]
    if (r0 != r5) goto .Lreject
    r0 = [r1+16]
    if (r0 != r6) goto .Lreject
    r0 = [r1+20]
    if (r0 != r7) goto .Lreject
    r2 = r2 | 8
    [r1+0] = r2
    csync
    r0 = [r1+0]
    r0 = r0 & 8
    if (r0 == 0) goto .Lreject
    r0 = [r1+4]                /* A pending stack exception invalidates startup. */
    r0 = r0 & 8
    if (r0 != 0) goto .Lreject
    goto fm1_cpu1_enter_user
.Lreject:
    r0 = 2
    goto fm1_cpu1_publish_and_park

/* Shared vector 1. No push, call, dereference of SP, or return from a fault.
   RETI is the delivery PC. It may be later than the offending instruction. */
    .globl fm1_cpu1_stack_exception
fm1_cpu1_stack_exception:
    cli
    r0 = cnum
    if (r0 == 0) goto .Lpark
    r1 = fm1_cpu1_stack_fault
    r2 = [r1+28]
    if (r2 != 0) goto .Lpark
    r2 = -1                   /* Nested capture stays incomplete. */
    [r1+28] = r2
    csync
    r2 = 0x01eef2d4
    r3 = [r2+0]
    [r1+0] = r3
    r3 = reti
    [r1+4] = r3
    r3 = usp
    [r1+8] = r3
    r3 = ssp
    [r1+12] = r3
    r3 = sp
    [r1+16] = r3
    r3 = rete
    [r1+20] = r3
    r3 = retx
    [r1+24] = r3
    csync
    [r1+28] = r0              /* Commit core 1 after all payload fields. */
    csync
    r0 = 4
    goto fm1_cpu1_publish_and_park
.Lpark:
    goto .Lpark

    .section .cpu1.scratch,"aw",@nobits
    .p2align 5
    .globl fm1_cpu1_stack_fault
fm1_cpu1_stack_fault:
    .space 32
