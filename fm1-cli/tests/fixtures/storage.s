/* Rebuild in this directory with the pi32v2 LLVM tools:
   clang --target=pi32v2 -c storage.s -o storage.o
   ld.lld -z max-page-size=4 -L../../../fm1-assets -L../../../fm1/runtime \
       --defsym=__fm1_storage_slots=3 --defsym=__fm1_storage_copy_sectors=2 \
       -Tfm1-assets.ld -Tfm1-storage.x storage.o -o storage.elf
*/
    .section .entry,"ax"
    .globl _start
_start:
    rts

    .section .fm1_assets,"a"
    .ascii "XIP"

    .section .preset,"",@progbits
    .ascii "preset"

    .section .empty,"",@progbits

    .section .too_big,"",@progbits
    .space 2 * 4096 - 2 * 256 + 1
