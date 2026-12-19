/* RTICX stores the browser future in main's stack frame. Reserve its
   directory page, ancestor cursors, suspended reads, and initialization
   space above the stack that runs the USB and panel tasks. */
SECTIONS { __sstack_top = __stack_top - 32K; }
__fm1_cpu0_stack_floor = __sstack_top - 24K;
ASSERT(__fm1_statics_end <= __fm1_cpu0_stack_floor, "USB browser statics overlap the CPU0 stacks")
ASSERT(__stack_top - __sstack_top == 32K, "USB browser needs a 32 KiB user stack")
