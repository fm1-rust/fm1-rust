/* Optional application-defined geometry. Each logical slot has two equal copies.
   The partition grows down from the calibration/preset boundary at 0xDC000.
   Reserve physical sectors without adding padding to the firmware image. */
PROVIDE(__fm1_storage_slots = 2);
PROVIDE(__fm1_storage_copy_sectors = 1);
ASSERT(__fm1_storage_slots >= 1 && __fm1_storage_slots <= 255 &&
       __fm1_storage_copy_sectors >= 1 && __fm1_storage_copy_sectors <= 255,
       "invalid FM-1 storage geometry")
__fm1_storage_bytes = __fm1_storage_slots * 2 * __fm1_storage_copy_sectors * 0x1000;
ASSERT(__fm1_storage_bytes <= 0xDC000 - 0x5000, "FM-1 storage exceeds application flash")
__fm1_storage_start = 0xDC000 - __fm1_storage_bytes;
__fm1_storage_limit = 0x02000000 + __fm1_storage_start - 0x4000;
ASSERT(LOADADDR(.data) + SIZEOF(.data) <= __fm1_storage_limit,
       "FM-1 application exceeds the storage boundary")
ASSERT(SIZEOF(.fm1_assets) == 0 || ADDR(.fm1_assets) + SIZEOF(.fm1_assets) <= __fm1_storage_limit,
       "FM-1 assets exceed the storage boundary")
