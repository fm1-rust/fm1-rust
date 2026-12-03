/* One trial per software reset. No pointer, length or branch target comes
   from retained SRAM. CPU0 reads the arena only after CPU1 is held. */
#include <stddef.h>
#include <stdint.h>
#include "layout.h"
typedef uint32_t u32;
#define REG(a) (*(volatile u32 *)(uintptr_t)(a))
#define MAGIC 0x53544b36u
#define READY 0x917c43acu
#define ARMED 0x43be908fu
enum { ABSENT = NTOTAL+1, DONE = NTOTAL };
enum { EVIDENCE, MISSED, LOST };
struct sample { u32 id, bank, phase, end, core, msg, reti, usp, ssp, sp, marks,
                    con, sh, sl, uh, ul, pc, value; };
struct row { struct sample s; u32 inside, outside, first, last, transport, handler, status, hash; };
struct log { u32 magic, complement, seq, inverse, stage, inv_stage, transport, handler;
             struct row rows[NTOTAL]; };
#define LOG ((volatile struct log *)(uintptr_t)JOURNAL)
#define S ((volatile struct sample *)(uintptr_t)SAMPLE)
_Static_assert(sizeof(struct log) <= SAMPLE - JOURNAL, "journal extent");
_Static_assert(sizeof(struct sample) == SAMPLE_BYTES && offsetof(struct sample, pc) == EXPECT_PC,
               "trial ABI");
_Static_assert(sizeof(struct sample) <= ARENA - SAMPLE && TOP + 4 < ARENA_END &&
               FLOOR + 16 - 6412 - 36 >= ARENA, "trial arena extent");
static inline void sync(void) { __asm__ volatile("csync" ::: "memory"); }
extern void fm1_cpu1_debug_access(u32 on), fm1_stack_test_irq(void),
            fm1_stack_test_vector(void), fm1_stack_test_dispatch(void);
extern const volatile u32 fm1_cpu1_stack_fault[8];
extern u32 fm1_cpu1_probe_run(u32 persistent);
extern __attribute__((noreturn)) void fm1_stack_test_reset(void);

static void stage(u32 seq, u32 state) {
    LOG->stage = 0;
    sync();
    LOG->seq = seq;
    LOG->inverse = ~seq;
    LOG->inv_stage = ~state;
    sync();
    LOG->stage = state;
    sync();
}
void fm1_stack_survey_begin(void) {
    LOG->magic = 0;
    sync();
    LOG->complement = ~MAGIC;
    stage(0, READY);
    sync();
    LOG->magic = MAGIC;
    sync();
}
static u32 checksum(const volatile struct row *r) {
    const volatile unsigned char *p = (const volatile unsigned char *)r;
    u32 h = 2166136261u;
    for (unsigned i = 0; i < offsetof(struct row, hash); ++i) h = (h ^ p[i])*16777619u;
    return h;
}
/* Address-dependent paint also detects lost retention independently of the
   header. The first and last four words lie beyond every trial footprint. */
static u32 paint(u32 address) { return PATTERN ^ address; }
static void finish(u32 seq) {
    volatile struct row *r = &LOG->rows[seq];
    r->s = *S;
    r->transport = LOG->transport;
    r->handler = LOG->handler;
    r->inside = r->outside = r->last = 0;
    r->first = UINT32_MAX;
    r->status = EVIDENCE;
    /* A mixed vector or a cause pending at normal completion leaves delivery
       ambiguous. Keep its raw registers and any committed writes. */
    u32 expected_msg = S->end == VECTOR ? (1u << 3) : 0;
    if (S->id != seq%NCASES || S->bank != seq/NCASES || S->core != seq/(2*NCASES) ||
        S->phase != 1 || (S->end != VECTOR && S->end != RETURNED) ||
        S->msg != expected_msg) r->status = MISSED;
    if (seq >= 2*NCASES && S->end == VECTOR && r->handler != 1) r->status = MISSED;
    for (u32 a = ARENA; a < ARENA_END; a += 4) {
        u32 v = REG(a);
        if (v == paint(a)) continue;
        if (a < ARENA+16 || a >= ARENA_END-16) r->status = LOST;
        if (a >= FLOOR && a < TOP) ++r->inside;
        else ++r->outside;
        if (r->first == UINT32_MAX) r->first = a;
        r->last = a;
    }
    /* Check exact controls, including addresses and payload. A silent or
       reset-cleared arena cannot pass as a suppressed store. */
    if (r->status == EVIDENCE && S->id <= 1) {
        u32 lo = S->id == 0 ? FLOOR + 16 - 6412 - 36 : FLOOR;
        unsigned words = S->id == 0 ? 9 : 1;
        if (S->end != RETURNED || S->msg != 0 || r->first != lo ||
            r->last != lo + 4*(words-1) || r->inside + r->outside != words)
            r->status = MISSED;
        for (unsigned i = 0; i < words; ++i)
            if (REG(lo+4*i) != WRITTEN) r->status = MISSED;
    }
    r->hash = checksum(r);
    sync();
}
/* Called on CPU0 once each boot. An interrupted shot occupies its own row. */
u32 fm1_stack_survey_next(void) {
    u32 n = LOG->seq, st = LOG->stage;
    if (LOG->magic != MAGIC || LOG->complement != ~MAGIC || n > NTOTAL ||
        LOG->inverse != ~n || LOG->inv_stage != ~st) return ABSENT;
    if (st == READY) return n;
    if (st != ARMED || n >= NTOTAL) return ABSENT;
    finish(n);
    stage(n+1, READY);
    return n+1;
}
static void survey_vectors(void) {
    u32 old = REG(0x01eee240) & 1;
    fm1_cpu1_debug_access(1);
    u32 protect = REG(0x01eee348);
    REG(0x01eee348) = protect & ~4u;
    sync();
    REG(0x01c7fe04) = (u32)(uintptr_t)fm1_stack_test_vector;
    REG(0x01c7ffe0) = (u32)(uintptr_t)fm1_stack_test_irq; /* SOFT0 = vector 120 */
    sync();
    REG(0x01eee348) = protect;
    sync();
    fm1_cpu1_debug_access(old);
}
__attribute__((noreturn)) void fm1_stack_survey_run(u32 seq) {
    __asm__ volatile("cli\n\tcsync" ::: "memory");
    /* Board started TIMER4/5 only to access the panel and watchdog. This
       terminal fixture owns both and makes no subsequent Board calls. */
    REG(0x10900) = 0x4000; /* TIMER5 */
    if (seq >= NTOTAL) fm1_stack_test_reset();
    for (u32 a = ARENA; a < ARENA_END; a += 4) REG(a) = paint(a);
    *S = (struct sample){ .id = seq%NCASES, .bank = seq/NCASES, .core = UINT32_MAX };
    LOG->transport = UINT32_MAX;
    LOG->handler = 0;
    sync();
    stage(seq, ARMED);
    survey_vectors();
    if (REG(0x01c7fe04) != (u32)(uintptr_t)fm1_stack_test_vector ||
        REG(0x01c7ffe0) != (u32)(uintptr_t)fm1_stack_test_irq) fm1_stack_test_reset();
    if (seq < 2*NCASES) fm1_stack_test_dispatch();
    else {
        LOG->transport = fm1_cpu1_probe_run(0); /* always holds CPU1 */
        if (S->end == VECTOR && LOG->transport == 4 && fm1_cpu1_stack_fault[7] == 1 &&
            fm1_cpu1_stack_fault[0] == S->msg && fm1_cpu1_stack_fault[1] == S->reti &&
            fm1_cpu1_stack_fault[2] == S->usp && fm1_cpu1_stack_fault[3] == S->ssp &&
            fm1_cpu1_stack_fault[4] == S->sp) LOG->handler = 1;
    }
    sync();
    fm1_stack_test_reset();
}
/* The panel uses scalar copies only. Verify each row before interpreting it. */
u32 fm1_stack_survey_read(u32 seq, u32 field) {
    if (seq >= NTOTAL || LOG->seq != NTOTAL) return UINT32_MAX;
    const volatile struct row *r = &LOG->rows[seq];
    if (r->hash != checksum(r)) return UINT32_MAX;
    switch (field) {
    case 0: return r->status;
    case 1: return r->s.end;
    case 2: return r->s.msg;
    case 3: return r->outside;
    case 4: return r->inside;
    case 5: return r->first;
    case 6: return r->last;
    case 7: return r->s.reti;
    case 8: return r->s.usp;
    case 9: return r->s.ssp;
    case 10: return r->s.marks;
    case 11: return r->s.pc;
    case 12: return r->s.con;
    case 13: return r->s.sh;
    case 14: return r->s.sl;
    case 15: return r->s.uh;
    case 16: return r->s.ul;
    case 17: return r->s.sp;
    case 18: return r->transport;
    case 19: return r->s.value;
    case 20: return r->handler;
    case 21: return r->s.phase;
    default: return UINT32_MAX;
    }
}
