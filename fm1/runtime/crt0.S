/* SPDX-FileCopyrightText: 2026 Julius Vitkauskas */
/* SPDX-License-Identifier: MIT-0 */
/* Start-up of an FM-1 application built with the open toolchain. m-bootloader calls the entry (0x02000120) with
   interrupts disabled, on its own stacks (m-bootloader docs/SPEC.md section 6.5); this sets up the application's
   stacks, saves the optional loader identity, copies SRAM code and .data, clears .bss and calls main. */

	/* All three addresses are word aligned. An empty range reads nothing. */
	.macro copy_words source, begin, end
	r1 = \source
	r2 = \begin
	r3 = \end
2:	if (r2 >= r3) goto 3f
	r0 = [r1+0]
	[r2+0] = r0
	r1 = r1 + 4
	r2 = r2 + 4
	goto 2b
3:
	.endm

	.section .entry,"ax"
	/* Keep a single reset entry so --wrap=_start works with either layout. */
	.globl _start
	.globl fm1_crt_start
_start:
	goto 1f				/* as JieLi's images start: an entry, and a return at +2 */
	rts
1:	cli
	goto __fm1_after_entry
fm1_crt_start:
	ssp = __sstack_top
	sp = __stack_top
	/* The application can reuse the loader image, including AC79BLID.
	   Save its twelve words before clearing RAM. The range is empty when
	   no reader links loader_id.o. Keep the copy outside .data and .bss. */
	copy_words 0x01c02040, __fm1_loader_id_start, __fm1_loader_id_end
	csync
	copy_words __data_load, __data_start, __data_end
	r2 = __bss_start
	r3 = __bss_end
	r0 = 0
4:	if (r2 >= r3) goto 5f
	[r2+0] = r0
	r2 = r2 + 4
	goto 4b
5:	call main
6:	goto 6b

/* A second PAC claim violates the reset contract. Keep the first
   owner's peripheral and interrupt state intact. The halted PC
   distinguishes this case from the application's panic handler. */
	.section .text.fm1_board_claim_failed,"ax",@progbits
	.globl fm1_board_claim_failed
fm1_board_claim_failed:
	cli
	csync
	.globl fm1_board_claim_halted
fm1_board_claim_halted:
	goto fm1_board_claim_halted

/* The pi32v2 LLVM backend can lower a trap (e.g. in an async timeout) to
   abort. A freestanding application may override this default halt. */
	.section .text.abort,"ax",@progbits
	.weak abort
abort:
	cli
	csync
1:	idle
	goto 1b
