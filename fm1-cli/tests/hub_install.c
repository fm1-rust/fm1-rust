/* Exercise the loader shipped by "fm1 package" against the pinned Felucca host
 * and NOR model. All protocol requests go through the model's SysEx transport.
 * The model supplies its own entry point for its synthetic test suites. */
#define main felucca_bounds_tests
#include "tests/ldr_bounds_test.c"
#undef main

int main(int argc, char **argv)
{
    if (argc != 2) return 2;
    FILE *f = fopen(argv[1], "rb");
    if (!f) return 2;
    /* The Hub removes the twenty product markers before serving UFW reads. */
    for (unsigned i = 0; i < 20; ++i) {
        if (fread(h_hdr + i * 47, 1, 47, f) != 47 || fgetc(f) == EOF) return 2;
    }
    if (fread(h_hdr + 940, 1, sizeof h_hdr - 940, f) != sizeof h_hdr - 940 ||
        fread(h_fl, 1, APP_HI, f) != APP_HI) return 2;
    fclose(f);
    h_fl_off = sizeof h_hdr;
    h_fl_size = APP_HI;

    begin("corrupted package");
    dev_init(0x4f00, 0x9000);
    memcpy(nor, h_fl, 0x4000);  /* the actual V15 boot head and chip key */
    memcpy(before, nor, sizeof nor);
    h_fl[0x5000] ^= 1;
    CHECK(run(0) < 0 && same(0, NOR_SIZE), "corrupt payload accepted or flash changed");
    h_fl[0x5000] ^= 1;

    begin("power loss during programming");
    cut_at = 20;
    if (!setjmp(cut_jmp)) {
        run(0);
        fprintf(stderr, "expected a power cut during programming\n");
        return 1;
    }
    check_recovery();
    CHECK(rec_valid(0xe4f00), "missing recovery record");
    cut_at = -1;
    end(run(0), 0);
    CHECK(app_is_pkg(), "installed app, assets or storage differ from the package");
    CHECK(same(0, 0x4000) && same(APP_HI, STG_LO) && same(GLOB_LO, NOR_SIZE),
          "bytes outside the installation and record regions changed");
    CHECK(!rec_valid(0xe4f00) && !rec_valid(REC_STOCK), "update record still valid");
    return fails || violations;
}
