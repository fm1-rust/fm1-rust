/* The standalone image owns 0x01c7c000..0x01c7f800 across software resets,
   below the m-bootloader mailbox (0x01c7fd80). See stack-test.x. */
#define JOURNAL       0x01c7c000
#define SAMPLE        0x01c7d600
#define ARENA         0x01c7d800
#define FLOOR         0x01c7f200
#define TOP           0x01c7f300
#define ARENA_END     0x01c7f800
#define PATTERN       0xa55ac33c
#define WRITTEN       0x13579bdf
#define NCASES        13
#define NTOTAL        (4*NCASES)

/* Offsets in the assembly-owned sample. Only CPU0 chooses the case and bank. */
#define CASE          0
#define BANK          4
#define PHASE         8
#define END_KIND      12
#define CORE          16
#define MSG           20
#define RETI_PC       24
#define USER_SP       28
#define SUP_SP        32
#define ACTIVE_SP     36
#define MARKS         40
#define CON           44
#define SSP_H         48
#define SSP_L         52
#define USP_H         56
#define USP_L         60
#define EXPECT_PC     64
#define VALUE         68
#define SAMPLE_BYTES  72
#define RETURNED      1
#define VECTOR        2
#define REJECTED      3
