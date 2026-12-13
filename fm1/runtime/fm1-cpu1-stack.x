/* Opt in at final link, after allocating an exclusive NOLOAD worker stack.
   An older BSP must fail the link rather than running Rust on its 1 KiB USP. */
EXTERN(fm1_cpu1_monitored_entry fm1_cpu1_stack_exception fm1_cpu1_limits_save fm1_cpu1_limits_restore)
__fm1_cpu1_boot_entry = fm1_cpu1_monitored_entry;
__fm1_cpu1_boot_exception = fm1_cpu1_stack_exception;
__fm1_cpu1_limits_save = fm1_cpu1_limits_save;
__fm1_cpu1_stack_cause = fm1_cpu1_stack_cause;
__fm1_cpu1_limits_restore = fm1_cpu1_limits_restore;
__fm1_cpu1_boot_usp = __fm1_cpu1_stack_top;
__fm1_paint_usp1 = __fm1_cpu1_stack_bottom;
__fm1_paint_end1 = __fm1_cpu1_stack_top;
ASSERT(__fm1_cpu1_stack_bottom >= __fm1_statics_end &&
       __fm1_cpu1_stack_bottom >= ORIGIN(ram) && __fm1_cpu1_stack_bottom < __fm1_cpu1_stack_top &&
       (__fm1_cpu1_stack_bottom & 3) == 0 && (__fm1_cpu1_stack_top & 3) == 0 &&
       __fm1_cpu1_stack_top <= __fm1_cpu0_stack_floor &&
       __fm1_cpu0_stack_floor <= __sstack_top && __sstack_top <= __stack_top && __stack_top <= ORIGIN(ram) + LENGTH(ram),
       "CPU1 worker stack overlaps BSP storage or CPU0 stacks, is empty or is misaligned")
