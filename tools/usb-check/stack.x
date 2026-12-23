/* The polling USB bench keeps the FAT32 mount and its suspended file
   operations on the user stack. The audio queue and the 32 KiB write
   buffer live in static SRAM. */
SECTIONS { __sstack_top = __stack_top - 112K; }
__fm1_cpu0_stack_floor = __sstack_top - 24K;
ASSERT(__fm1_statics_end <= __fm1_cpu0_stack_floor, "USB bench statics overlap CPU0 stacks")
ASSERT(__stack_top - __sstack_top == 112K, "USB bench needs a 112 KiB user stack")
ASSERT(__stack_top <= 0x01c7c000 && 0x01c7c80c <= 0x01c7fd80, "USB report overlaps application RAM or mailbox")
