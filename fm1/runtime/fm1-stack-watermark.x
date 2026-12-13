/* Opt in after the final stack layout, including fm1-cpu1-stack.x if used.
   Only the explicitly linked paint object adds code to the reset path. */
EXTERN(fm1_paint_stacks)
__fm1_after_entry = fm1_paint_stacks;
__fm1_paint_cpu0 = DEFINED(__fm1_cpu0_stack_floor) ? __fm1_cpu0_stack_floor : __sstack_top - 8K;
ASSERT(__fm1_paint_cpu0 >= __fm1_statics_end && __fm1_paint_cpu0 < __sstack_top &&
       __sstack_top < __stack_top && __stack_top <= ORIGIN(ram) + LENGTH(ram) &&
       (__fm1_paint_cpu0 & 3) == 0 && (__sstack_top & 3) == 0 && (__stack_top & 3) == 0,
       "invalid CPU0 stack watermark bounds")
