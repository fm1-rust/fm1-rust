/* SPDX-License-Identifier: MPL-2.0 */
/* Copyright (C) 2026 Henri David. Adapted from felucca-bsp's chip/fm1_cache_ram.h,
 * which follows cache_way_config in JieLi's AC79 SDK. */

/* uint32_t fm1_cache_select(uint32_t dcache, uint32_t icache)
 * Select the ways which stay caches and invalidate every line. CPU0 only, with
 * CPU1 held. Return 0 without touching the cache or tags on a 10 ms timeout
 * or if the poll limit is reached first.
 *
 * No code or data in flash is reachable while the cache is off. This routine
 * runs from SRAM with interrupts masked and calls nothing. */
	.equ CACHE_CON, 0x1eee008	/* DCACHE_WAY at +4, ICACHE_WAY at +8 */
	.equ CACHE_IDLE, 1 << 14
	.equ TICKS, 0x10804		/* TIMER4, 24 MHz */
	.equ TIMEOUT, 10 * 24000
	.equ MAX_POLLS, 1000000		/* independent of TIMER4 */

/* Zero the words from start up to end. r1 holds zero. */
	.macro clear_tags start, end
	r0 = \start - 4
	r1 = 0
	r5 = \end - 4
1:	[++r0=4] = r1
	if (r0 < r5) goto 1b
	.endm

	.section .data.fm1_cache_ram,"ax",@progbits
	.p2align 1
	.globl fm1_cache_select
	.type fm1_cache_select,@function
fm1_cache_select:
	[--sp] = {r8-r4}
	r2 = icfg
	cli
	csync
	r3 = CACHE_CON
	r5 = TICKS
	r6 = [r5+0]
	r7 = TIMEOUT + 1
	r8 = MAX_POLLS
.Lidle:
	r4 = [r3+0]
	if ((r4 & CACHE_IDLE) != 0) goto .Lselect
	r4 = [r5+0]
	r4 = r4 - r6
	if (r4 >= r7) goto .Ltimeout
	if (--r8 != 0) goto .Lidle
.Ltimeout:
	icfg = r2
	csync
	r0 = 0
	goto .Ldone
.Lselect:
	r5 = r4 & 0xfffffcff		/* both caches off, r4 keeps the old value */
	[r3+0] = r5
	csync
	ssync
	[r3+4] = r0
	[r3+8] = r1
	clear_tags 0x1f00000, 0x1f04000
	clear_tags 0x1f08000, 0x1f0a200
	clear_tags 0x1f0b000, 0x1f0b200
	csync
	ssync
	[r3+0] = r4
	csync
	ssync
	icfg = r2
	csync
	r0 = 1
.Ldone:
	{r8-r4} = [sp++]
	rts
	.size fm1_cache_select, . - fm1_cache_select
