/* The CPU1 reset prefix, when present, jumps to _start after holding
   the worker. Preserve the bootloader entry and return at +2 on CPU0. */
    .section .entry.stack_paint,"ax",@progbits
    /* Optional stack labels must never pull in an unused worker. */
    .weak __fm1_paint_usp1, __fm1_paint_end1
    .weak fm1_cpu1_sstack_bottom, fm1_cpu1_sstack_top
    .globl _start
    .globl fm1_paint_stacks
_start:
fm1_paint_stacks:
    goto 1f
    rts
1:  cli
    r2 = 0xa55ac33c
    .macro paint bottom, top
    r0 = \bottom
    r1 = \top
1:  if (r0 >= r1) goto 2f
    [r0+0] = r2
    r0 = r0 + 4
    goto 1b
2:
    .endm
    paint __fm1_paint_cpu0, __stack_top
    paint __fm1_paint_usp1, __fm1_paint_end1
    paint fm1_cpu1_sstack_bottom, fm1_cpu1_sstack_top
    goto fm1_crt_start

/* C ABI. Read only the executing core's stacks. Do not create references
   to live frames. A word that still matches the paint is only an estimate. */
    .section .text.fm1_stack_free,"ax",@progbits
    .globl fm1_user_stack_free
fm1_user_stack_free:
    r0 = cnum
    if (r0 != 0) goto 1f
    r0 = __sstack_top
    r1 = __stack_top
    goto 3f
1:  r0 = __fm1_paint_usp1
    r1 = __fm1_paint_end1
    goto 3f
    .globl fm1_supervisor_stack_free
fm1_supervisor_stack_free:
    r0 = cnum
    if (r0 != 0) goto 2f
    r0 = __fm1_paint_cpu0
    r1 = __sstack_top
    goto 3f
2:  r0 = fm1_cpu1_sstack_bottom
    r1 = fm1_cpu1_sstack_top
3:  [--sp] = {r4}
    r2 = r0
    r3 = 0xa55ac33c
4:  if (r2 >= r1) goto 5f
    r4 = [r2+0]
    if (r4 != r3) goto 5f
    r2 = r2 + 4
    goto 4b
5:  r0 = r2 - r0
    {r4} = [sp++]
    rts
