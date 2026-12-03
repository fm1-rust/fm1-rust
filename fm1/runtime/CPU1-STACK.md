# AC791N CPU1 worker stack

The CPU1 ROM entry runs in supervisor mode. A worker image can select its
final user stack before the first return to user mode. The existing
`cpu1-probe` boot protocol still validates the challenge, core number, active
SP, USP and SSP. CPU1 calls its single linked `fm1_cpu1_probe_word` entry
only after validating the context. A persistent worker can publish readiness
there and call its nonreturning worker without writing SP a second time.

Allocate a private, permanently live NOLOAD worker stack in the downstream
linker script. Export `__fm1_cpu1_stack_bottom` and `__fm1_cpu1_stack_top`
in that allocation. Export `__fm1_cpu0_stack_floor` as the lowest address
reserved by CPU0's stacks. Include `fm1-cpu1-stack.x` in the final link.
The script checks alignment, nonempty bounds, RAM limits, BSP statics and the
CPU0 floor. The application's linker layout must also exclude live application
objects, DMA arenas and custom sections from the stack. The linker cannot
discover those ownership relationships. An archived, ordinary CPU1 probe uses
its original 1 KiB USP.

The monitored entry masks CPU1 interrupts, installs the BSP's original 1 KiB
SSP and the selected USP without using either stack for spills, programs the
four bounds and reads them back. It changes only bit 3 in EMU_CON and checks
the enable and pending stack cause before `rti`. Both the CPU1 entry and CPU0
check the final USP. This implementation programs the lower address and the
empty top as the hardware limits. The allocated memory interval is half open.
The floor-word control passed on the tested FM-1. Holding SP at the empty top
produced no recorded stack exception. A store through that same SP changed
the one-past-end word. A startup mismatch parks the peer before worker startup.

During rendering and flash checkpoints the monitor stays armed. Vector 1 is
the BSP's existing shared vector. Its CPU1 path runs from SRAM, uses no stack
and records EMU_MSG, RETI, USP, SSP, SP, RETE and RETX. It commits a final word
of 1 and publishes the existing terminal peer status. CPU0 checks the latched
CPU1 stack cause as well as the reply. It restores the previous bank limits
only after confirming hold. A CPU0 exception on this vector parks CPU0 as in
the existing peer protocol. The fault record is NOLOAD scratch valid for that
launch. CPU0 can read it after confirmed hold when the final word is 1. RETI
identifies delivery. Pertinent evidence for an arbitrary fault may precede
that PC. CPU1 never unwinds or returns to the failed worker. A live render
slot that was on CPU1 remains with its last owner. On the tested FM-1,
adjacent storage may already be corrupt when the handler runs. Reclaiming
the slot or resuming work on CPU0 requires an independent containment argument.

## Safety claim and release decision

The stack switch and bank programming are BSP responsibilities. No safe Rust
API in this change promises that the monitor confines arbitrary safe Rust.
Such a promise needs a hardware or toolchain argument covering every legal
stack growth, ABI spill and access, including exception entry, before a byte
outside the allocation can change or an invalid frame can be used. A slow
poll, post-job scan, or terminal reply cannot repair an earlier write into a
live Rust object. Application code should retain the frame-size reductions
and measured margins independently of the monitor.

The [hardware survey](../../docs/cpu1-stack-qualification.md#fm-1-hardware-result)
found that even one push at the floor changes the first forbidden word and
raises the stack exception. Keep the monitor for fault reporting.

A fixed firmware image can establish a stack bound at link time. Start at
the actual entry for each stack and combine live caller depths with reachable
callees in the final machine code, including pushes, builtins, C and assembly.
Account for indirect targets, bounded recursion and exception entry on the
appropriate bank. An unresolved edge, dynamic allocation or nesting depth
leaves the bound unknown unless an audited upper bound covers it. Compare
the result for each phase against the linker allocation.

A compiler-enforced alternative checks the prospective SP before the first
spill or stack access on every frame growth path, including split adjustments,
dynamic and realigned frames and hand assembly. A failure must branch to a
terminal path without another push. An unsafe launcher that relies on the
worker fitting must require the caller to establish that bound for the linked
image.

CPU0 has two lifetimes. WaveGraph's graph construction borrows part of the
future supervisor region while ordinary IRQs are masked. A sound boot layout
must still reserve a disjoint place for asynchronous exception entry. A
separate boot stack or an explicitly owned, nonoverlapping boot USP and
exception SSP can provide that. Tighten the USP to its steady-state floor
after initialization unwinds, check the live registers, then enable nested
RTICX interrupts. Include the maximum permitted nesting in the SSP budget.
This patch activates the production monitor on CPU1 only.
