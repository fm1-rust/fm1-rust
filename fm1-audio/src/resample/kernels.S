/* AC791N C ABI. r0 walks word-aligned [left, right] frames. r1 walks
 * coefficients, r2 points at the output, and r3 counts groups of 16.
 * As in the mixer, limit each hardware repeat to 16 iterations so an
 * interrupt need not wait through a whole 64- or 128-tap convolution.
 *
 * For a pair, the low and high halfwords are the two Q14 coefficients
 * for this frame. Broadcast each to both channels. Reversing an interval
 * reverses the tap order AND exchanges its left and right phase endpoints.
 * The single-row kernel needs just one halfword per frame.
 */
    .macro fir name, stride
    .section .text.fm1_audio_fir_v1_\name,"ax",@progbits
    .p2align 1
    .global fm1_audio_fir_v1_\name
    .hidden fm1_audio_fir_v1_\name
    .type fm1_audio_fir_v1_\name,@function
fm1_audio_fir_v1_\name:
    [--sp] = {r9-r4}
    r5_r4 = 0
    r7_r6 = 0
.Lgroup\@:
    rep 16 {
        r8 = [r0++=4]
        .ifc \name,single
        r9 = h[r1++=2] (u)
        .else
        r9 = [r1++=\stride]
        r7_r6 += r8.h,r8.l *|* r9.h,r9.h (ssat)
        .endif
        r5_r4 += r8.h,r8.l *|* r9.l,r9.l (ssat)
    }
    if (--r3 != 0) goto .Lgroup\@
    .ifc \name,reverse
    d[r2++=8] = r7_r6
    d[r2+0] = r5_r4
    .else
    d[r2++=8] = r5_r4
    .ifnc \name,single
    d[r2+0] = r7_r6
    .endif
    .endif
    {r9-r4} = [sp++]
    rts
    .size fm1_audio_fir_v1_\name, .-fm1_audio_fir_v1_\name
    .endm

    fir pair, 4
    fir reverse, -4
    fir single, 2
