/* CPU0 only, while CPU1 is held. WL82 csfr.h: q32DSP(1), words 0x34..0x39. */
#include <stdint.h>
typedef uint32_t u32;
#define C1_REG(n) (*(volatile u32 *)(uintptr_t)(0x01eef200u + 4u*(n)))
#define CON C1_REG(0x34)
extern volatile u32 fm1_cpu1_stack_fault[8];
static u32 saved_con, saved_bounds[4];
static void sync(void) { __asm__ volatile("csync" ::: "memory"); }

void fm1_cpu1_limits_save(void) {
    fm1_cpu1_stack_fault[7] = 0; /* NOLOAD record, invalid until this peer commits it */
    sync();
    saved_con = CON;
    for (unsigned i = 0; i < 4; ++i) saved_bounds[i] = C1_REG(0x36 + i);
}

void fm1_cpu1_limits_restore(void) {
    CON &= ~8u;
    sync();
    for (unsigned i = 0; i < 4; ++i) C1_REG(0x36 + i) = saved_bounds[i];
    sync();
    CON = (CON & ~8u) | (saved_con & 8u);
    sync();
}

u32 fm1_cpu1_stack_cause(void) { return C1_REG(0x35) & 8u; }
