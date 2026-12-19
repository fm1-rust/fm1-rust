/* SPDX-FileCopyrightText: 2026 Julius Vitkauskas */
/* SPDX-License-Identifier: MIT-0 */
/* An FM-1 application: code in the flash window from 0x02000120 (where the bootloader calls it), data and stacks
   in one SRAM region below the retained area (0x01C7C000..). The region covers the RAM of the bootloader
   (0x01C02000..0x01C0A800), the update stage and the download plug-ins. None of them is live while an application
   runs from flash: the CRT leaves the bootloader's stacks at once, the entry never returns, and an application
   hands over by a reset. */
ENTRY(__fm1_image_entry)
EXTERN(_start)
MEMORY {
  /* fm1-assets.ld opts into the larger combined application and assets area. */
  flash (rx) : ORIGIN = 0x02000120,
               LENGTH = DEFINED(__fm1_assets_xip_end) ? __fm1_assets_xip_end - 0x02000120 : 0x8EEE0
  ram (rwx) : ORIGIN = 0x01C00000, LENGTH = 0x7C000
}
SECTIONS {
  /* Only the CPU1 probe images pull the early hold routine from the archive. */
  .entry : {
    KEEP(*(.entry.cpu1_probe))
    KEEP(*(.entry))
    /* EXTERN in fm1-stack-watermark.x retains the optional prefix. A dead
       call to a stack reader can also extract watermark.o from a Rust rlib. */
    *(.entry.stack_paint)
  } > flash
  /* A direct reference to the optional symbol extracts the worker from
     the archive even when only a dependency enabled cpu1-probe. */
  __fm1_image_entry = DEFINED(fm1_cpu1_probe_reset) ? ADDR(.entry) : _start;
  .text : { *(.text*) *(.rodata*) . = ALIGN(4); } > flash
  .fm1_product_id : { KEEP(*(.fm1_product_id)) } > flash
  /* Storage the CRT neither copies nor clears. The radio's buffers (.fm1_stage) stay first, at the bottom of SRAM. */
  .fm1_uninit (NOLOAD) : ALIGN(32) {
    *(.fm1_stage .fm1_stage.*)
    *(.fm1_uninit .fm1_uninit.* .fm1_plugins .fm1_plugins.* .fm1_app .fm1_app.*)
    . = ALIGN(4);
  } > ram
  .bss (NOLOAD) : ALIGN(4) { __bss_start = .; *(.bss*) *(COMMON) . = ALIGN(4); __bss_end = .; } > ram
  /* .data holds the code that runs from SRAM. A direct call reaches 4 MiB, so from 0x01C00000 it could not be
     called from flash, nor call back. Keep it at 0x01C40000 or above. This wastes nothing: statics that need more
     than the 256 KiB below push it up. */
  .data MAX(__bss_end, 0x01C40000) : {
    __data_start = .;
    *(.cpu1.text*)
    __fm1_storage_ram_start = .;
    *(.fm1_storage_ram)
    __fm1_storage_ram_end = .;
    *(.data*)
    . = ALIGN(4);
    __data_end = .;
  } > ram AT> flash
  __data_load = LOADADDR(.data);
  .cpu1_scratch (NOLOAD) : { *(.cpu1.scratch) } > ram
  __fm1_statics_end = .;
  __sstack_top = ORIGIN(ram) + LENGTH(ram) - 0x2000;
  __stack_top = ORIGIN(ram) + LENGTH(ram);
}
/* Reserve 8 KiB each for the supervisor and application stacks. */
ASSERT(__fm1_statics_end <= __sstack_top - 0x2000, "FM-1 statics overlap reserved stacks")
ASSERT(__fm1_image_entry == ORIGIN(flash), "FM-1 reset entry must be first in flash")

/* fm1-stack-watermark.x can insert stack painting before stack setup. */
PROVIDE(__fm1_after_entry = fm1_crt_start);

/* A worker image can select a BSP-managed user stack with fm1-cpu1-stack.x. */
PROVIDE(__fm1_cpu1_boot_entry = fm1_cpu1_entry);
PROVIDE(__fm1_cpu1_boot_exception = fm1_cpu1_probe_exception);
PROVIDE(__fm1_cpu1_boot_usp = fm1_cpu1_ustack_top);
PROVIDE(__fm1_cpu1_limits_save = fm1_cpu1_no_limits);
PROVIDE(__fm1_cpu1_limits_restore = fm1_cpu1_no_limits);
PROVIDE(__fm1_cpu1_stack_cause = fm1_cpu1_no_stack_cause);
