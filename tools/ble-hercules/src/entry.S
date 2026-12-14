/* SPDX-License-Identifier: MPL-2.0
 * Interrupt entries adapted from felucca-bsp chip/fm1_ble.h (Henri David).
 * Preserve the pi32v2 exception frame and call the translated handlers. */
.section .text.isr_ble_event,"ax",@progbits
.globl isr_ble_event
isr_ble_event:
    [--sp] = {psr, rets, reti}
    [--sp] = {r3-r0}
    call ble_wl82_event_irq
    {r3-r0} = [sp++]
    {psr, rets, reti} = [sp++]
    csync
    rti

.section .text.isr_ble_rx,"ax",@progbits
.globl isr_ble_rx
isr_ble_rx:
    [--sp] = {psr, rets, reti}
    [--sp] = {r3-r0}
    call ble_wl82_rx_irq
    {r3-r0} = [sp++]
    {psr, rets, reti} = [sp++]
    csync
    rti

.section .text.fm1_ble_irq_save,"ax",@progbits
.globl fm1_ble_irq_save
fm1_ble_irq_save:
    r0 = icfg
    cli
    csync
    rts
