/* SPDX-FileCopyrightText: 2026 Julius Vitkauskas */
/* SPDX-License-Identifier: MIT-0 */
/* AC791N ROM entry and stack switch adapted from the FM-1 app4 hardware test.
   See the cpu1-probe section of the BSP README for the source and protocol. */

/* m-bootloader enters here only in the probe image. Hold the peer before
   the ordinary CRT initializes RAM. */
	.section .entry.cpu1_probe,"ax",@progbits
	.globl fm1_cpu1_probe_reset
fm1_cpu1_probe_reset:
	goto 1f
	rts
1:	cli
	ssp = __sstack_top
	sp = __stack_top
	call fm1_cpu1_hold
	goto _start

/* Keep seed in the reset section. A live CPU0 launch always calls it,
   so the linker retains the early hold exactly when the probe is used. */
	.globl fm1_cpu1_seed
fm1_cpu1_seed:
	r1 = fm1_cpu1_request
	[r1+0] = r0
	r2 = 0
	[r1+32] = r2
	[r1+36] = r2
	[r1+40] = r2
	[r1+44] = r2
	[r1+48] = r2
	csync
	rts

/* Pass the optional record address as data. An extern Rust static itself
   cannot have a null address. Only the monitored image links the record. */
	.section .rodata.fm1_cpu1_stack_record,"a",@progbits
	.p2align 2
	.globl fm1_cpu1_stack_record
fm1_cpu1_stack_record:
	.long __fm1_cpu1_stack_record

/* During the exchange only CPU1 writes the reply. */
	.section .text.fm1_cpu1_mail,"ax",@progbits
	.globl fm1_cpu1_reply
fm1_cpu1_reply:
	csync
	r1 = fm1_cpu1_response
	r0 = [r1+0]
	rts

/* The complete peer path is copied into SRAM by crt0. The bootstrap passes
   only the challenge by value. A persistent worker may use shared atomics. */
	.section .cpu1.text.entry,"ax",@progbits
	/* Weak defaults allow dead Rust callers to be discarded without
	   rooting the worker. fm1-cpu1-stack.x selects the monitored entry. */
	.weak __fm1_cpu1_boot_entry
__fm1_cpu1_boot_entry:
	.globl fm1_cpu1_entry
fm1_cpu1_entry:
	cli
	r0 = 0
	icfg = r0
	usp = fm1_cpu1_ustack_top
	sp = fm1_cpu1_sstack_top
	ssp = fm1_cpu1_sstack_top
	.globl fm1_cpu1_enter_user
fm1_cpu1_enter_user:
	reti = .Luser
	rti
.Luser:
	cli
	r0 = 0
	icfg = r0
	r1 = fm1_cpu1_response
	r2 = cnum
	[r1+4] = r2
	r3 = usp
	[r1+8] = r3
	r4 = sp
	[r1+12] = r4
	r5 = ssp
	[r1+16] = r5
	r0 = 1
	if (r2 != r0) goto .Lbad_context
	r0 = __fm1_cpu1_boot_usp
	if (r3 != r0) goto .Lbad_context
	if (r4 != r0) goto .Lbad_context
	r0 = fm1_cpu1_sstack_top
	if (r5 != r0) goto .Lbad_context
	r1 = fm1_cpu1_request
	r0 = [r1+0]
	call fm1_cpu1_probe_word
	goto .Lpublish
.Lbad_context:
	r0 = 2
	.globl fm1_cpu1_publish_and_park
fm1_cpu1_publish_and_park:
.Lpublish:
	csync
	r1 = fm1_cpu1_response
	[r1+0] = r0
	csync
.Lpark:
	goto .Lpark

/* The persistent probe reports boot or protocol status and keeps running on
   its private stack. The context samples before this word stay immutable. */
	.globl fm1_cpu1_audio_ready
fm1_cpu1_audio_ready:
	csync
	r1 = fm1_cpu1_response
	[r1+0] = r0
	csync
	rts

/* Vector 1 is shared. A CPU1 exception can arrive before its stack is
   usable. A CPU0 exception during bring-up must never resume through CPU1. */
	.weak __fm1_cpu1_boot_exception
__fm1_cpu1_boot_exception:
	.globl fm1_cpu1_probe_exception
fm1_cpu1_probe_exception:
	cli
	r0 = cnum
	if (r0 == 0) goto .Lpark
	r0 = 4
	goto .Lpublish

	/* The boot mailbox and stacks live outside Rust's .bss. A worker's
	   own mailbox can live in .bss, cleared under hold before release. */
	.section .cpu1.scratch,"aw",@nobits
	.p2align 5
fm1_cpu1_request:
	.space 32
	.globl fm1_cpu1_response
fm1_cpu1_response:
	.space 32
	/* The monitored stack script overrides these optional paint bounds. */
	.weak __fm1_paint_usp1
__fm1_paint_usp1:
	.space 1024
	.weak __fm1_paint_end1
__fm1_paint_end1:
	.weak __fm1_cpu1_boot_usp
__fm1_cpu1_boot_usp:
	.globl fm1_cpu1_ustack_top
fm1_cpu1_ustack_top:
	.globl fm1_cpu1_sstack_bottom
fm1_cpu1_sstack_bottom:
	.space 1024
	.globl fm1_cpu1_sstack_top
fm1_cpu1_sstack_top:
