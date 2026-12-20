//! CPU1 only reads the request, its own state, and TIMER4. Prior contents
//! of the output buffer cannot affect the worker. Kani treats atomics
//! sequentially. Cache visibility and timing still need hardware tests.

use super::*;

// Each TIMER4 read can return any value, including a rollover between reads.
#[allow(dead_code, reason = "Kani selects this clock stub by name.")]
fn clock() -> u32 {
    kani::any()
}

#[kani::proof]
#[kani::stub(cycles, clock)]
#[kani::unwind(65)]
fn worker_poll_cannot_panic() {
    let mailbox = Mailbox::new();
    let last: u32 = kani::any();
    let paused = kani::any();
    let mut worker = Worker { last, paused };
    let posted = kani::any();
    let gate = kani::any();
    let check = kani::any();
    let release = kani::any();
    mailbox.request.job.store(posted, Relaxed);
    mailbox.request.gate.store(gate, Relaxed);
    mailbox.request.check.store(check, Relaxed);
    mailbox.request.release.store(release, Relaxed);
    mailbox.reply.done.store(last, Relaxed);

    let result = worker.poll(&mailbox);
    let next = last.wrapping_add(1);
    let valid = posted == next && check == (!posted ^ gate);
    let completes = if paused.is_some() {
        assert!(result.is_ok());
        release == next
    } else {
        assert_eq!(result.is_err(), posted != last && !valid);
        valid && gate != next
    };
    let expected = if completes { next } else { last };
    assert_eq!(worker.last, expected);
    assert_eq!(observe(&mailbox.reply.done), expected);
    if paused.is_some() {
        assert_eq!(worker.paused.is_some(), release != next);
    } else if valid && gate == next {
        assert!(worker.paused.is_some());
        assert_eq!(observe(&mailbox.reply.held), next);
    }
}

// The poll proof above runs both real 64-frame loops. The handoff depends
// only on sequence words, so allow every digest in the multi-step proof.
#[allow(dead_code, reason = "Kani selects this renderer stub by name.")]
fn any_digest(_: &[AtomicU32], _: u32, _: u32, _: u32) -> u32 {
    kani::any()
}

#[kani::proof]
#[kani::stub(cycles, clock)]
#[kani::stub(render_half, any_digest)]
fn delayed_job_requires_release_then_discard() {
    let mailbox = Mailbox::new();
    let mut pipe = Pipeline {
        accepted: DELAYED - 1,
        ..Pipeline::default()
    };
    let mut worker = Worker {
        last: pipe.accepted,
        paused: None,
    };
    mailbox.reply.done.store(worker.last, Relaxed);
    mailbox.submit(pipe.job());
    assert!(worker.poll(&mailbox).is_ok());

    // CPU0 only grants the release after committing a silent refill.
    let take =
        |p: &Pipeline| p.try_take(observe(&mailbox.reply.done), observe(&mailbox.reply.held));
    assert_eq!(take(&pipe), Ok(Action::Silence));
    let stale: u32 = kani::any();
    kani::assume(stale != DELAYED);
    mailbox.release(stale);
    assert!(worker.poll(&mailbox).is_ok());
    assert_eq!(observe(&mailbox.reply.done), DELAYED - 1);

    pipe.silenced = true;
    mailbox.release(pipe.job());
    assert!(worker.poll(&mailbox).is_ok());
    assert_eq!(take(&pipe), Ok(Action::Discard));
}

// The portable mixer operates independently on each frame. Check all
// positions and PCM words, including values that saturate the left lane.
#[kani::proof]
#[kani::unwind(4)]
fn cpu0_frame_cannot_panic_or_accept_a_corrupt_word() {
    use crate::protocol::{OVERTONE, valid_frame};
    use fm1_audio::mix;

    let job = kani::any();
    let index: u8 = kani::any();
    kani::assume(usize::from(index) < OUTPUT_FRAMES);
    let frame = u32::from(index);
    let tone = OVERTONE[usize::from(index)];
    let word: u32 = kani::any();
    let mut block = [[word.cast_signed(); 2]];
    mix::mono_i16(&mut block, &[tone], [mix::Gain::UNITY, mix::Gain::ZERO]);
    assert_eq!(
        valid_frame(job, frame, block[0], tone),
        word == sample(job, frame)
    );
}

#[kani::proof]
fn cpu0_decision_cannot_panic_or_play_the_delayed_job() {
    let pipe = Pipeline {
        accepted: kani::any(),
        silenced: kani::any(),
        discarded: kani::any(),
    };
    let done = kani::any();
    let held = kani::any();
    let job = pipe.job();
    match pipe.try_take(done, held) {
        Ok(Action::Play) => {
            assert!(done == job && job != DELAYED);
        }
        Ok(Action::Silence) => {
            assert!(job == DELAYED && held == job && !pipe.silenced);
            assert_eq!(done, DELAYED - 1);
        }
        Ok(Action::Discard) => {
            assert!(job == DELAYED && done == job && pipe.silenced);
        }
        Err(_) => {}
    }
}
