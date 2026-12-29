/* This standalone bench uses a 42 KiB supervisor stack. It has its
   own CPU0 task, user stack and statics. It cannot qualify DJFM. */
SECTIONS { __sstack_top = __stack_top - 32K; }
__fm1_cpu0_stack_floor = __sstack_top - 42K;
ASSERT(__fm1_statics_end + 1024 <= __fm1_cpu0_stack_floor, "USB66 stack gap under 1 KiB")
ASSERT(__sstack_top - __fm1_cpu0_stack_floor == 42K, "USB66 needs a 42 KiB supervisor stack")
SECTIONS {
    .probe_stacks __fm1_cpu0_stack_floor (NOLOAD) : {
        . += __stack_top - __fm1_cpu0_stack_floor;
    } > ram
}
