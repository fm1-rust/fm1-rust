/* SPDX-FileCopyrightText: 2026 Julius Vitkauskas */
/* SPDX-License-Identifier: MIT-0 */
/* An FM-1 application: code in the flash window from 0x02000120 (where the bootloader calls it), data and stacks
   in one SRAM region below the retained area (0x01C7C000..). The region covers the RAM of the bootloader
   (0x01C02000..0x01C0A800), the update stage and the download plug-ins. The CRT switches stacks and saves
   the optional loader identity before reusing RAM. The application hands over by a reset. */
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
  /* Only a linked installer references the Firmware Hub package marker. */
  .fm1_product_id : { *(.fm1_product_id) } > flash
  /* Give the radio its own output so application input order cannot put
     .fm1_stage or .fm1_stage.* ahead of it or count it in SIZEOF(.fm1_stage). */
  .fm1_radio (NOLOAD) : ALIGN(32) { *(.fm1_radio) } > ram
  .fm1_stage (NOLOAD) : ALIGN(32) { *(.fm1_stage .fm1_stage.*) } > ram
  .fm1_plugins (NOLOAD) : { *(.fm1_plugins .fm1_plugins.*) } > ram
  .fm1_app (NOLOAD) : { *(.fm1_app .fm1_app.*) } > ram
  .fm1_uninit (NOLOAD) : { *(.fm1_uninit .fm1_uninit.*) } > ram
  .bss (NOLOAD) : ALIGN(4) { __bss_start = .; *(.bss*) *(COMMON) . = ALIGN(4); __bss_end = .; } > ram
  /* .data holds the code that runs from SRAM. A direct call reaches 4 MiB, so from 0x01C00000 it could not be
     called from flash, nor call back. Round the destination up to the strictest
     input alignment. The CRT also copies whole words from the flash load address. */
  .data ALIGN(MAX(__bss_end, 0x01C40000), ALIGNOF(.data)) : ALIGN(4) {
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
  /* Above the .data floor, clear of the original record at 0x01c02040.
     Empty unless the application links the bootloader identity reader. */
  .fm1_loader_id (NOLOAD) : ALIGN(4) {
    __fm1_loader_id_start = .;
    *(.fm1_loader_id)
    __fm1_loader_id_end = .;
  } > ram
  __fm1_statics_end = .;
  __sstack_top = ORIGIN(ram) + LENGTH(ram) - 0x2000;
  __stack_top = ORIGIN(ram) + LENGTH(ram);
}
/* Reserve 8 KiB each for the supervisor and application stacks. */
ASSERT(__fm1_statics_end <= __sstack_top - 0x2000, "FM-1 statics overlap reserved stacks")
ASSERT(SIZEOF(.fm1_loader_id) == 0 ||
       (SIZEOF(.fm1_loader_id) == 48 && __fm1_loader_id_start >= MAX(__data_end, 0x01C02070)),
       "bootloader identity must occupy 48 bytes beyond the original record and CRT ranges")
ASSERT((__data_load & 3) == 0 && (__data_start & 3) == 0 && (__data_end & 3) == 0 &&
       (__bss_start & 3) == 0 && (__bss_end & 3) == 0, "unaligned CRT word range")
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
