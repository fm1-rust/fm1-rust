/* The enabled CPU1 user trials exercise the production entry before
   reprogramming their own bank. These allocations belong to this ELF. */
SECTIONS {
  .stack_test_worker (NOLOAD) : ALIGN(32) {
    __fm1_cpu1_stack_bottom = .;
    . += 2K;
    __fm1_cpu1_stack_top = .;
  } > ram
}
__fm1_cpu0_stack_floor = __sstack_top - 8K;
INCLUDE fm1-cpu1-stack.x
__fm1_cpu1_boot_exception = fm1_stack_test_vector;
__fm1_cpu1_boot_entry = fm1_stack_test_boot;
ASSERT(__stack_top <= 0x01c7c000 && 0x01c7f800 <= 0x01c7fd80, "stack survey retained area overlaps RAM")
