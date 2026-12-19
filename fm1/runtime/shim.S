/* SPDX-FileCopyrightText: 2026 Julius Vitkauskas */
/* SPDX-License-Identifier: MIT-0 */
/* The pi32v2 Rust target has no inline assembly or interrupt ABI. Keep
   each entry separate so the linker can discard unused instructions. */
	.macro entry name
	.section .text.\name,"ax",@progbits
	.p2align 1
	.globl \name
	.type \name,@function
\name:
	.endm

/* Match Clang's interrupt frame. The Rust callback follows the C ABI. */
	entry fm1_timer5_isr
	[--sp] = {psr, reti}
	[--sp] = {rets, r3-r0}
	call rust_timer5_tick
	{rets, r3-r0} = [sp++]
	{psr, reti} = [sp++]
	rti

	entry fm1_core_id
	r0 = cnum
	rts

	entry fm1_cli
	cli
	rts

	entry fm1_irq_save
	r0 = icfg
	cli
	csync
	rts

	entry fm1_set_icfg
	csync
	icfg = r0
	csync
	rts

	entry fm1_csync
	csync
	rts

	entry fm1_ssync
	ssync
	rts

/* Pass the staging address and length through an opaque call so the
   compiler must publish the bytes before SPI1 starts reading them. */
	entry fm1_dma_publish
	csync
	rts

/* A CPU1 hold can raise a delayed bus fault. Keep the 256 NOPs and
   countdown together so Rust cannot shorten the settling interval. */
	entry fm1_cpu1_hold_delay
	r0 = 256
1:	nop
	if (--r0 != 0) goto 1b
	rts
