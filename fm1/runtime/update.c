/* M-UPGRADE stage one on CPU0. The Rust caller owns USB0 and StoragePort
 * throughout the synchronous session; the C protocol retains no callback
 * context outside it. The storage driver parks a live peer on every transfer. */
#include <stdint.h>
#include "cpu1_state.h"
#define REG(a) (*(volatile uint32_t *)(uintptr_t)(a))
#define FM1_HUB_FULL_ID 1  /* The Hub uses the plain identity query. */
#define FELUCCA_OTA_DRYRUN 0

/* The packager reads these exact bytes (no terminator) from the ELF. */
#if FM1_PACKAGE_ID
__attribute__((used, section(".fm1_product_id")))
static const char product[sizeof FELUCCA_ID - 1] = FELUCCA_ID;
#endif

extern int fm1_update_probe(void);
extern int fm1_update_erase(unsigned off);
extern int fm1_update_io(unsigned off, const uint8_t *src, uint8_t *dst, unsigned n);
extern int fm1_update_tx(void *, const uint8_t *, unsigned);
extern unsigned fm1_update_rx(void *, uint8_t *, unsigned);
extern void fm1_update_poll(void *);
extern void fm1_update_detach(void);
static void *link;
static uint32_t start;
static uint8_t frame[640];

static uint32_t ota_now_ms(void) { return (REG(0x10804) - start) / 24000u; }
static void ota_idle(void) { fm1_update_poll(link); }
static int ota_wire_send(const uint8_t *p, uint32_t n) { return fm1_update_tx(link, p, n); }
static int ota_frame_get(const uint8_t **p, uint32_t *n) {
    *n = fm1_update_rx(link, frame, sizeof frame);
    *p = frame;
    return *n != 0;
}
static void ota_frame_done(void) {}
static void ota_show(uint32_t step, int32_t code) { (void)step; (void)code; }
static int ota_erase(uint32_t off) { return fm1_update_erase(off); }
static int ota_prog(uint32_t off, const void *p, uint32_t n) { return fm1_update_io(off, p, 0, n); }
static int ota_fread(uint32_t off, void *p, uint32_t n) { return fm1_update_io(off, 0, p, n); }

static int hold_for_reset(void) {
    unsigned flags;
    __asm__ volatile("%0 = icfg\n\tcli\n\tcsync" : "=r"(flags) :: "memory");
    if (fm1_cpu1_try_hold()) return 1;
    __asm__ volatile("icfg = %0\n\tcsync" :: "r"(flags) : "memory");
    return 0;
}
static void ota_commit(const uint8_t *record) {
    fm1_update_detach();
    fm1_cpu1_debug_access(1);
    REG(0x01eee348) = 0; /* release CPU0's retained-RAM write limit */
    __asm__ volatile("csync" ::: "memory");
    volatile uint8_t *dest = (volatile uint8_t *)0x01c7fd88;
    for (unsigned i = 0; i < 112; ++i) dest[i] = record[i];
    __asm__ volatile("ssync\n\tcsync" ::: "memory");
    REG(0x10000) |= 0x10;
    for (;;) {}
}

#include "felucca/ota.c"

int fm1_update_session(void *context) {
    if (fm1_update_probe()) return -15;
    link = context;
    start = REG(0x10804);
    int rc = ota_session();
    link = 0;
    return rc;
}
