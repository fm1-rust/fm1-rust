use super::*;

const CURSOR_BITS: u32 = (0x1_2345 << 8) | (17 << 26);
const PCM: [[i16; 2]; 128] = [[1, -1]; 128];

#[derive(Default, Debug)]
struct Mock {
    launch_error: bool,
    poll_error: bool,
    short: bool,
    pending: bool,
    input_remaining: u32,
    output_remaining: u32,
    previous: (u32, u16),
}

impl Controller for Mock {
    type Error = ();
    const MAX_INPUT_FRAMES: usize = 160;
    const MAX_OUTPUT_FRAMES: usize = 128;

    fn validate(&self, job: &Job<'_>) -> Result<(), ()> {
        (job.con1() == 0xac44_bb80).then_some(()).ok_or(())
    }

    fn launch(&mut self, job: Job<'_>) -> Result<(), ()> {
        assert_eq!(job.con1(), 0xac44_bb80);
        assert_eq!(Job::STEREO_STRIDE, 0x0001_0002);
        assert_eq!(
            usize::try_from(job.input_frames()).ok(),
            Some(job.input().len())
        );
        assert_eq!(job.output_frames(), 128);
        self.previous = (job.con0(), job.history()[47]);
        if self.launch_error { Err(()) } else { Ok(()) }
    }

    fn poll(&mut self) -> Poll<Result<Completion<'_>, ()>> {
        if core::mem::take(&mut self.pending) {
            return Poll::Pending;
        }
        if self.poll_error {
            return Poll::Ready(Err(()));
        }
        Poll::Ready(Ok(Completion {
            input_remaining: self.input_remaining,
            output_remaining: self.output_remaining,
            con0: CURSOR_BITS | 0x8200_00ff,
            history: &[7; 48],
            output: if self.short { &PCM[..1] } else { &PCM },
        }))
    }
}

fn stream() -> Stream {
    Stream::new(48_000, 44_100).expect("16-bit rates")
}

#[test]
fn invalid_offers_never_reach_the_engine() {
    for rate in [0, 65_536, 96_000] {
        assert!(Stream::new(rate, 44_100).is_none());
        assert!(Stream::new(48_000, rate).is_none());
    }
    assert!(Stream::new(1, 65_535).is_some());
    assert_eq!(capacity(1 << 30, usize::MAX), None);
    let mut engine = JlSrc::new(Mock::default());
    let mut deck = stream();
    let mut out = [[0; 2]; 129];
    for (n, m) in [(0, 128), (160, 0), (161, 128), (160, 129)] {
        let result = engine.submit(&mut deck, &[[0; 2]; 161][..n], &mut out[..m]);
        assert!(matches!(result, Err(Error::Capacity)));
    }
    assert!(!deck.blocked && !engine.blocked);
}

#[test]
fn unsupported_rate_preserves_history_and_leaves_the_other_deck_playable() {
    let mut engine = JlSrc::new(Mock::default());
    let mut a = Stream::new(32_000, 44_100).expect("valid fields");
    let mut b = stream();
    let mut out = [[0; 2]; 128];

    // Deck A previously ran on a controller supporting 32 kHz. Keep its
    // saved position intact so it can return to that controller.
    a.history.fill(9);
    a.cursor = CURSOR_BITS;
    assert!(matches!(
        engine.submit(&mut a, &PCM, &mut out),
        Err(Error::Rejected(()))
    ));
    assert!(!a.blocked);
    assert_eq!(a.history, [9; 48]);
    assert_eq!(a.cursor, CURSOR_BITS);
    assert_eq!(out, [[0; 2]; 128]);

    let mut job = engine.submit(&mut b, &PCM, &mut out).expect("launch");
    assert!(matches!(job.poll(), Poll::Ready(Ok(_))));
    assert_eq!(out, PCM);
}

#[test]
fn partial_transfer_preserves_the_tail_and_separates_decks() {
    let mut engine = JlSrc::new(Mock {
        pending: true,
        ..Mock::default()
    });
    let mut a = stream();
    let mut b = stream();
    let mut out = [[0; 2]; 128];
    for (deck, frames, leftover, free) in [(&mut a, 160, 21, 0), (&mut b, 136, 0, 3)] {
        out.fill([0; 2]);
        engine.driver.input_remaining = leftover;
        engine.driver.output_remaining = free;
        let mut job = engine
            .submit(deck, &[[0; 2]; 160][..frames], &mut out)
            .expect("launch");
        if job.engine.driver.pending {
            assert!(job.poll().is_pending());
        }
        assert_eq!(job.engine.driver.previous, (1, 0));
        let Poll::Ready(Ok(progress)) = job.poll() else {
            unreachable!()
        };
        let expected = if frames == 160 {
            (139, 128)
        } else {
            (136, 125)
        };
        assert_eq!((progress.consumed, progress.produced), expected);
        assert!(matches!(job.poll(), Poll::Ready(Err(Error::Finished))));
        assert_eq!(&out[..expected.1], &PCM[..expected.1]);
    }
    assert_eq!(&out[125..], &[[0; 2]; 3]);

    engine.driver.input_remaining = 160;
    engine.driver.output_remaining = 128;
    for reset in [false, true] {
        if reset {
            a.reset();
        }
        let mut job = engine
            .submit(&mut a, &[[0; 2]; 160], &mut out)
            .expect("launch");
        let expected = if reset { (1, 0) } else { (CURSOR_BITS | 1, 7) };
        assert_eq!(job.engine.driver.previous, expected);
        let Poll::Ready(Ok(progress)) = job.poll() else {
            unreachable!()
        };
        assert_eq!((progress.consumed, progress.produced), (0, 0));
    }
}

#[test]
fn malformed_or_failed_completion_never_commits() {
    for (input_remaining, output_remaining, short, poll_error) in [
        (161, 126, false, false),
        (0, 129, false, false),
        (0, 124, true, false),
        (0, 126, false, true),
    ] {
        let mut engine = JlSrc::new(Mock {
            input_remaining,
            output_remaining,
            short,
            poll_error,
            ..Mock::default()
        });
        let mut deck = stream();
        let mut out = [[0; 2]; 128];
        let mut job = engine
            .submit(&mut deck, &[[0; 2]; 160], &mut out)
            .expect("launch");
        let Poll::Ready(Err(error)) = job.poll() else {
            unreachable!()
        };
        let expected = if poll_error {
            Error::Controller(())
        } else {
            Error::InvalidCompletion
        };
        assert_eq!(error, expected);
        assert!(deck.blocked && engine.blocked);
        assert_eq!(deck.history, [0; 48]);
        assert_eq!(out, [[0; 2]; 128]);
    }
}

#[test]
#[allow(
    clippy::forget_non_drop,
    reason = "Exercise the forgotten-transfer contract explicitly"
)]
fn abandoned_or_failed_launch_blocks_both_resources() {
    for launch_error in [false, true] {
        let mut engine = JlSrc::new(Mock {
            launch_error,
            ..Mock::default()
        });
        let mut deck = stream();
        let mut out = [[0; 2]; 128];
        let input = [[0; 2]; 160];
        let result = engine.submit(&mut deck, &input, &mut out);
        if launch_error {
            assert!(matches!(result, Err(Error::Controller(()))));
        } else {
            core::mem::forget(result.expect("launch"));
        }
        let mut fresh = JlSrc::new(Mock::default());
        assert!(matches!(
            fresh.submit(&mut deck, &input, &mut out),
            Err(Error::StreamBlocked)
        ));
        deck.reset();
        assert!(matches!(
            engine.submit(&mut deck, &input, &mut out),
            Err(Error::EngineBlocked)
        ));
    }
}
