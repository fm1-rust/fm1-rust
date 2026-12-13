/* Include AFTER fm1.ld (or fm1-assets.ld) in XIP firmware that resets
   instead of returning to a loader or update stage. m-bootloader SPEC 11.8.
   These regions are neither initialized nor cleared by the CRT. */
MEMORY {
  fm1_stage (rw) : ORIGIN = 0x01C0C000, LENGTH = 80K
  fm1_plugins (rw) : ORIGIN = 0x01C20000, LENGTH = 64K
  fm1_app (rw) : ORIGIN = 0x01C30000, LENGTH = 64K
}
SECTIONS {
  .fm1_stage (NOLOAD) : ALIGN(32) { *(.fm1_stage .fm1_stage.*) } > fm1_stage
  .fm1_plugins (NOLOAD) : ALIGN(32) { *(.fm1_plugins .fm1_plugins.*) } > fm1_plugins
  .fm1_app (NOLOAD) : ALIGN(32) { *(.fm1_app .fm1_app.*) } > fm1_app
}
ASSERT(ORIGIN(flash) == 0x02000120 && __fm1_image_entry == ORIGIN(flash),
       "extra FM-1 SRAM requires the XIP entry")
ASSERT(ORIGIN(fm1_stage) >= 0x01C0A800 &&
       ORIGIN(fm1_stage) + LENGTH(fm1_stage) <= ORIGIN(fm1_plugins) &&
       ORIGIN(fm1_plugins) + LENGTH(fm1_plugins) <= ORIGIN(fm1_app) &&
       ORIGIN(fm1_app) + LENGTH(fm1_app) <= ORIGIN(ram),
       "extra FM-1 SRAM overlaps loader or application RAM")
