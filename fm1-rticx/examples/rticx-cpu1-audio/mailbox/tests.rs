use super::*;
use crate::protocol::JOBS;
use core::mem::{align_of, offset_of, size_of};

#[test]
fn writers_occupy_separate_lines() {
    assert_eq!(align_of::<Mailbox>(), 32);
    assert_eq!(offset_of!(Mailbox, reply), 32);
    assert_eq!(offset_of!(Mailbox, pcm), 64);
    assert_eq!(size_of::<Mailbox>(), 576);
}

#[test]
fn only_the_delayed_job_is_discarded() {
    let mailbox = Mailbox::new();
    let mut worker = Worker::default();
    let mut pipe = Pipeline::default();
    let mut block = [[0; 2]; OUTPUT_FRAMES];
    assert_eq!(mailbox.ticks(), 0);
    worker.poll(&mailbox).expect("idle worker");

    for job in 1..=JOBS {
        assert_eq!(pipe.job(), job);
        mailbox.submit(job);
        worker.poll(&mailbox).expect("current job");
        if job == DELAYED {
            // Only the first half belongs to this job. The audio interrupt
            // must leave its last complete stereo block intact.
            let previous = block;
            assert_eq!(observe(&mailbox.reply.done), DELAYED - 1);
            assert_eq!(observe(&mailbox.reply.held), DELAYED);
            assert_eq!(mailbox.pcm[63].load(Relaxed), sample(DELAYED, 63));
            assert_eq!(mailbox.pcm[64].load(Relaxed), sample(DELAYED - 1, 64));
            assert_eq!(mailbox.try_mix(&pipe, &mut block), Ok(Action::Silence));
            assert_eq!(block, previous);

            mailbox.release(DELAYED - 1);
            worker.poll(&mailbox).expect("stale release");
            assert_eq!(observe(&mailbox.reply.done), DELAYED - 1);
            assert_eq!(mailbox.pcm[64].load(Relaxed), sample(DELAYED - 1, 64));

            pipe.silenced = true;
            mailbox.release(job);
            worker.poll(&mailbox).expect("matching release");
            assert_eq!(mailbox.pcm[127].load(Relaxed), sample(DELAYED, 127));
            assert_eq!(mailbox.try_mix(&pipe, &mut block), Ok(Action::Discard));
            assert_eq!(block, previous);
            pipe.discarded = true;
        } else {
            assert_eq!(mailbox.try_mix(&pipe, &mut block), Ok(Action::Play));
            assert_eq!(block[0][1].cast_unsigned(), sample(job, 0));
            pipe.accepted = pipe.accepted.saturating_add(1);
        }
    }
    assert_eq!(pipe.accepted, 511);
    assert!(pipe.silenced && pipe.discarded);
}

#[test]
fn skipped_or_corrupted_requests_never_complete() {
    let mailbox = Mailbox::new();
    let mut worker = Worker::default();
    mailbox.submit(2);
    assert_eq!(worker.poll(&mailbox), Err(()));
    mailbox.submit(1);
    mailbox.request.check.store(0, Relaxed);
    assert_eq!(worker.poll(&mailbox), Err(()));
    assert_eq!(observe(&mailbox.reply.done), 0);
}

#[test]
fn reject_corrupt_samples_and_checksums_independently() {
    let mailbox = Mailbox::new();
    mailbox.submit(1);
    Worker::default().poll(&mailbox).expect("complete job");
    let pipe = Pipeline::default();
    let mut block = [[0; 2]; OUTPUT_FRAMES];
    for word in [&mailbox.pcm[127], &mailbox.reply.checksum] {
        let original = word.load(Relaxed);
        word.store(original ^ 1, Relaxed);
        assert_eq!(mailbox.try_mix(&pipe, &mut block), Err("DATA"));
        word.store(original, Relaxed);
    }
    assert_eq!(mailbox.try_mix(&pipe, &mut block), Ok(Action::Play));
}
