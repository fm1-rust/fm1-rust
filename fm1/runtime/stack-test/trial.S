/* Sample layout shared with examples/stack-test/survey.rs. Offsets are bytes. */
    .equ SAMPLE,      0x01c7d600
    .equ FLOOR,       0x01c7f200
    .equ TOP,         0x01c7f300
    .equ WRITTEN,     0x13579bdf
    .equ NCASES,      13
    .equ CASE,        0
    .equ BANK,        4
    .equ PHASE,       8
    .equ END_KIND,    12
    .equ CORE,        16
    .equ MSG,         20
    .equ RETI_PC,     24
    .equ USER_SP,     28
    .equ SUP_SP,      32
    .equ ACTIVE_SP,   36
    .equ MARKS,       40
    .equ CON,         44
    .equ SSP_H,       48
    .equ SSP_L,       52
    .equ USP_H,       56
    .equ USP_L,       60
    .equ EXPECT_PC,   64
    .equ VALUE,       68
    .equ RETURNED,    1
    .equ VECTOR,      2
    .equ REJECTED,    3

    .section .cpu1.text.stack_trial,"ax",@progbits
    .globl fm1_stack_test_boot
fm1_stack_test_boot:
    cli
    r1 = SAMPLE
    r0 = [r1+BANK]
    r2 = 3
    if (r0 == r2) goto .Lrom_supervisor
    r0 = [r1+CASE]
    if (r0 != 0) goto fm1_cpu1_monitored_entry
    /* The disabled control can run even if this silicon ignores EMU bounds. */
    r0 = 0
    icfg = r0
    usp = __fm1_cpu1_stack_top
    sp = fm1_cpu1_sstack_top
    ssp = fm1_cpu1_sstack_top
    goto fm1_cpu1_enter_user

.Lrom_supervisor:
    /* Test the actual CPU1 supervisor mode the ROM supplies. No regular CPU1
       IRQ or exception return is needed to bootstrap an SSP experiment. */
    r0 = 0
    icfg = r0
    usp = __fm1_cpu1_stack_top
    sp = fm1_cpu1_sstack_top
    ssp = fm1_cpu1_sstack_top
    r12 = 1
    goto .Ltrial

    .globl fm1_cpu1_probe_word
    .globl fm1_stack_test_dispatch
fm1_cpu1_probe_word:
fm1_stack_test_dispatch:
    cli
    r0 = SAMPLE
    r1 = [r0+BANK]
    r1 = r1 & 1
    r12 = 0
    if (r1 == 0) goto .Ltrial
    /* Enter the supervisor test through a real SOFT0 interrupt. All other
       regular sources are masked on this core. CPU0 installed both vectors. */
    r1 = 0x01eef100
    r2 = 0
    r3 = r1
    r4 = 16
2:  [r3+0] = r2
    r3 = r3 + 4
    r4 = r4 - 1
    if (r4 != 0) goto 2b
    r2 = 0xff
    [r1+164] = r2            /* ILAT_CLR */
    r2 = 1
    [r1+60] = r2             /* SOFT0, priority zero, enabled */
    [r1+160] = r2            /* ILAT_SET */
    csync
    r0 = 0x300
    icfg = r0
    csync
3:  goto 3b                  /* CPU0 deadline or watchdog bounds a missing IRQ */

    .globl fm1_stack_test_irq
fm1_stack_test_irq:
    cli
    r12 = 1
.Ltrial:
    r0 = 0
    icfg = r0
    r15 = 0                  /* Number of post-instruction markers retired */
    r13 = SAMPLE
    r2 = [r13+BANK]
    r0 = r2 >> 1             /* groups: CPU0 USP, SSP, CPU1 USP, SSP */
    r1 = cnum
    if (r0 != r1) goto .Lreject
    r14 = 0x01eef0d0
    if (r1 == 0) goto 1f
    r14 = 0x01eef2d0
1:  r3 = usp
    r4 = ssp
    r5 = sp
    r2 = r2 & 1
    if (r2 != r12) goto .Lreject
    if (r2 != 0) goto 2f
    /* USP can be a saved register while user SP advances in a Rust frame. */
    r0 = __sstack_top
    r6 = __stack_top
    r7 = cnum
    if (r7 == 0) goto 9f
    r0 = __fm1_cpu1_stack_bottom
    r6 = __fm1_cpu1_stack_top
9:  if (r5 < r0) goto .Lreject
    if (r5 > r6) goto .Lreject
    goto 3f
2:  if (r5 != r4) goto .Lreject
3:  r0 = [r14+0]
    r1 = -9
    r0 = r0 & r1
    [r14+0] = r0
    csync
    r1 = [r14+0]
    r1 = r1 & 8
    if (r1 != 0) goto .Lreject
    /* Leave the other stack usable on exception entry. Bound it around its
       actual private allocation. No call or push is made on the test stack. */
    r3 = TOP
    r4 = FLOOR
    r5 = __stack_top
    r6 = __sstack_top
    r7 = __sstack_top
    r8 = __fm1_cpu0_stack_floor
    r1 = cnum
    if (r1 == 0) goto 4f
    r5 = __fm1_cpu1_stack_top
    r6 = __fm1_cpu1_stack_bottom
    r7 = fm1_cpu1_sstack_top
    r8 = fm1_cpu1_sstack_bottom
4:  if (r2 != 0) goto 5f
    usp = r3
    r5 = r3
    r6 = r4
    goto 6f
5:  ssp = r3
    r7 = r3
    r8 = r4
6:  sp = r3
    [r14+8] = r7
    [r14+12] = r8
    [r14+16] = r5
    [r14+20] = r6
    r1 = [r14+4]
    r1 = r1 & 8
    if (r1 == 0) goto 9f
    [r14+4] = r1             /* W1C only a pending stack cause */
9:  csync
    r1 = [r13+CASE]
    if (r1 == 0) goto 7f
    r0 = r0 | 8
7:  [r14+0] = r0
    csync
    r1 = [r14+0]
    r2 = r1 ^ r0
    r2 = r2 & 8
    if (r2 != 0) goto .Lreject
    r1 = [r13+CASE]
    if (r1 == 0) goto .Ldispatch
    r1 = [r14+8]
    if (r1 != r7) goto .Lreject
    r1 = [r14+12]
    if (r1 != r8) goto .Lreject
    r1 = [r14+16]
    if (r1 != r5) goto .Lreject
    r1 = [r14+20]
    if (r1 != r6) goto .Lreject
    r1 = [r14+4]
    if (r1 != 0) goto .Lreject

.Ldispatch:
    r1 = [r13+CASE]
    r2 = NCASES
    if (r1 >= r2) goto .Lreject
    r2 = fm1_stack_test_ops
    r1 = r1 << 2
    r2 = r2 + r1
    r2 = [r2+0]
    [r13+EXPECT_PC] = r2
    r0 = 1
    [r13+PHASE] = r0
    csync
    r4 = WRITTEN
    r5 = r4
    r6 = r4
    r7 = r4
    r8 = r4
    r9 = r4
    r10 = r4
    r11 = r4
    r12 = r4
    goto r2

.Lin:
    r0 = FLOOR + 4
    sp = r0
    [--sp] = {r4}           /* lowest valid word */
    goto .Lmarkers
.Lmove:
    r0 = FLOOR
    sp = r0
    sp += -4
    goto .Lmarkers
.Lpush:
    r0 = FLOOR
    sp = r0
    [--sp] = {r4}
    goto .Lmarkers
.Lnine:
    r0 = FLOOR + 16
    sp = r0
    [--sp] = {r12-r4}       /* five forbidden words, four valid */
    goto .Lmarkers
.Llarge:
    r0 = FLOOR + 16
    sp = r0
    sp += -4096
    sp += -2316
    [--sp] = {r12-r4}       /* the WaveGraph allocation and memcpy save */
    goto .Lmarkers
.Lgpr:
    r0 = FLOOR + 16
    sp = r0
    sp += -4096
    sp += -2316
    r0 = sp
    [r0+0] = r4
    goto .Lmarkers
.Lderived:
    r0 = FLOOR
    sp = r0
    r1 = sp
    r1 = r1 - 4
    [r1+0] = r4             /* SP remains legal: distinguishes an SP comparator */
    goto .Lmarkers
.Lempty:
    r0 = TOP
    sp = r0
    goto .Lmarkers
.Lhigh:
    r0 = TOP
    sp = r0
    sp += 4
    goto .Lmarkers
.Ltopstore:
    r0 = TOP
    sp = r0
    [sp+0] = r4             /* first byte above the allocation */
    goto .Lmarkers
.Ldirect:
    r0 = FLOOR
    sp = r0
    sp += -4
    [sp+0] = r4
    goto .Lmarkers
.Lpop:
    r0 = TOP
    sp = r0
    {r4} = [sp++]           /* one-past-end read followed by SP movement */
.Lmarkers:
    .rept 16
    r15 += 1
    .endr
    r0 = RETURNED
    goto .Lcapture
.Lreject:
    r0 = REJECTED
    goto .Lcapture
    .globl fm1_stack_test_vector
fm1_stack_test_vector:
    cli
    r0 = VECTOR
.Lcapture:
    /* Reconstruct pointers from constants even on unexpected vector entry.
       A wrong-core or nested vector parks and lets the watchdog end the shot. */
    cli
    r13 = SAMPLE
    r1 = [r13+BANK]
    r1 = r1 >> 1
    r2 = cnum
    if (r1 != r2) goto .Lpark
    r1 = [r13+END_KIND]
    if (r1 != 0) goto .Lpark
    r1 = -1
    [r13+END_KIND] = r1
    csync
    [r13+CORE] = r2
    r14 = 0x01eef0d0
    if (r2 == 0) goto 8f
    r14 = 0x01eef2d0
8:  r1 = [r14+4]
    [r13+MSG] = r1
    r1 = reti
    [r13+RETI_PC] = r1
    r1 = usp
    [r13+USER_SP] = r1
    r1 = ssp
    [r13+SUP_SP] = r1
    r1 = sp
    [r13+ACTIVE_SP] = r1
    [r13+MARKS] = r15
    [r13+VALUE] = r4
    r1 = [r14+0]
    [r13+CON] = r1
    r1 = [r14+8]
    [r13+SSP_H] = r1
    r1 = [r14+12]
    [r13+SSP_L] = r1
    r1 = [r14+16]
    [r13+USP_H] = r1
    r1 = [r14+20]
    [r13+USP_L] = r1
    csync
    [r13+END_KIND] = r0
    csync
    /* Exercise the real terminal vector after taking the bench observation.
       CPU0 compares both records after hold, while the stack test stays armed. */
    if (r2 == 0) goto 9f
    r1 = VECTOR
    if (r0 == r1) goto fm1_cpu1_stack_exception
9:  /* Stop the monitor only at the terminal observation. No stack accesses
       follow. CPU0 will hold CPU1 before requesting a whole-chip reset. */
    r1 = [r14+0]
    r3 = -9
    r1 = r1 & r3
    [r14+0] = r1
    csync
    if (r2 == 0) goto fm1_stack_test_reset
    r0 = 4
    goto fm1_cpu1_publish_and_park
.Lpark:
    goto .Lpark

    .globl fm1_stack_test_reset
fm1_stack_test_reset:
    cli
    r0 = 0x01c7fd80
    r1 = 0
    [r0+0] = r1
    [r0+4] = r1
    [r0+8] = r1
    [r0+12] = r1
    csync
    r0 = 0x10000
    r1 = [r0+0]
    r1 = r1 | 16
    [r0+0] = r1
    csync
    goto .Lpark

    .section .rodata.stack_test_ops,"a",@progbits
    .p2align 2
fm1_stack_test_ops:
    .long .Llarge, .Lin, .Lmove, .Lpush, .Lnine, .Llarge, .Lgpr
    .long .Lderived, .Lempty, .Lhigh, .Ltopstore, .Ldirect, .Lpop
