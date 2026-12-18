/* RTICX retains its task futures in the entry frame. Leave room on
   both stacks for the host, display transfers, and nested interrupts. */
__sstack_top = __stack_top - 24K;
__fm1_cpu0_stack_floor = __sstack_top - 24K;
ASSERT(__fm1_cpu0_stack_floor >= __fm1_statics_end, "RTICX BLE stacks overlap application data")
