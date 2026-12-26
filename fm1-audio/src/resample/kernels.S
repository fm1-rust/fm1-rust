/* AC791N C ABI. r0 walks word-aligned [left, right] frames. r1 walks
 * coefficients, r2 points at the output, and r3 counts groups of 16.
 * As in the mixer, limit each hardware repeat to 16 iterations so an
 * interrupt need not wait through a whole 64- or 128-tap convolution.
 *
 * For a pair, the low and high halfwords are the two Q14 coefficients
 * for this frame. Broadcast each to both channels. Reversing an interval
 * reverses the tap order AND exchanges its left and right phase endpoints.
 * For an exact 48 kHz row the halves instead weight successive frames.
 */
    .macro fir_start name
    .section .text.fm1_audio_fir_v1_\name,"ax",@progbits
    .p2align 1
    .global fm1_audio_fir_v1_\name
    .hidden fm1_audio_fir_v1_\name
    .type fm1_audio_fir_v1_\name,@function
fm1_audio_fir_v1_\name:
    [--sp] = {r9-r4}
    r5_r4 = 0
    r7_r6 = 0
    .endm

    .macro fir_end name
    {r9-r4} = [sp++]
    rts
    .size fm1_audio_fir_v1_\name, .-fm1_audio_fir_v1_\name
    .endm

    .macro fir name, stride
    fir_start \name
.Lgroup\@:
    rep 16 {
        r8 = [r0++=4]
        r9 = [r1++=\stride]
        r7_r6 += r8.h,r8.l *|* r9.h,r9.h (ssat)
        r5_r4 += r8.h,r8.l *|* r9.l,r9.l (ssat)
    }
    if (--r3 != 0) goto .Lgroup\@
    .ifc \name,reverse
    d[r2++=8] = r7_r6
    d[r2+0] = r5_r4
    .else
    d[r2++=8] = r5_r4
    d[r2+0] = r7_r6
    .endif
    fir_end \name
    .endm

    fir pair, 4
    fir reverse, -4

    /* The low and high halfwords now hold adjacent taps of one phase.
     * Reading 64 frames backwards implements the reflected row since
     * sum(x[i] * w[63-i]) = sum(x[63-i] * w[i]). The generated rows
     * bound all partial sums, so neither ordering saturates. */
    .macro fir_words name, stride
    fir_start \name
.Lgroup\@:
    rep 8 {
        r9 = [r1++=4]
        r8 = [r0++=\stride]
        r5_r4 += r8.h,r8.l *|* r9.l,r9.l (ssat)
        r8 = [r0++=\stride]
        r5_r4 += r8.h,r8.l *|* r9.h,r9.h (ssat)
    }
    if (--r3 != 0) goto .Lgroup\@
    d[r2+0] = r5_r4
    fir_end \name
    .endm

    fir_words words, 4
    fir_words words_reverse, -4
