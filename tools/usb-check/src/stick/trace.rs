//! Take a bounded history of the operations that actually reach the stick.
//! Avoid formatting, allocations, or extra USB traffic in the audio loop.
//! Only the final text survives reset. Never retain payloads or handles.
#![forbid(unsafe_code)]

use super::{
    Capture, FIFO_BLOCKS, Outcome, Stage, Stats, description,
    media::{self, Disk, Sector},
};
use crate::handoff::Log;
use core::fmt::{self, Write};
use fm1::{
    time::{Timers, cycles},
    usb_host::{Diagnostics, Error, Port},
    usb_midi::UsbLog,
};
use fm1_fat32::{BlockDevice, BlockWrite, usb::WritableDrive};
use heapless::{Deque, String};

#[derive(Clone, Copy)]
struct Operation {
    kind: &'static str,
    lba: u32,
    blocks: u32,
    us: u32,
    ok: bool,
}

impl fmt::Display for Operation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let status = if self.ok { "ok" } else { "failed" };
        write!(
            f,
            "{} lba={} blocks={} us={} {status}",
            self.kind, self.lba, self.blocks, self.us
        )
    }
}

#[derive(Default)]
pub(super) struct Trace {
    pub(super) capacity: u32,
    pub(super) driver: Option<Error>,
    usb: Diagnostics,
    transport: Option<Error>,
    recent: Deque<Operation, 8>,
    longest: Option<Operation>,
}

impl Trace {
    // A sector can be cached or coalesced. Time the physical request
    // below those layers, including a failed command's entire wait.
    pub(super) async fn observe(
        &mut self,
        kind: &'static str,
        lba: u32,
        blocks: u32,
        io: impl Future<Output = Result<(), Error>>,
    ) -> Result<(), Error> {
        let start = cycles();
        let result = io.await;
        let elapsed = cycles().wrapping_sub(start);
        self.remember(Operation {
            kind,
            lba,
            blocks,
            us: elapsed / (Timers::CRYSTAL_HZ / 1_000_000),
            ok: result.is_ok(),
        });
        if let Err(error) = result {
            self.driver = Some(error);
        }
        result
    }

    fn remember(&mut self, op: Operation) {
        if self.longest.is_none_or(|old| old.us < op.us) {
            self.longest = Some(op);
        }
        if self.recent.is_full() {
            self.recent.pop_front();
        }
        let _ = self.recent.push_back(op);
    }

    // Preserve both the class result and the lower-level endpoint error
    // before dropping the port. An unsuccessful file operation can have
    // a clean transport, e.g. on a full disk.
    pub(super) fn snapshot(&mut self, port: &Port<'_>) {
        self.usb = port.diagnostics();
        self.transport = port.last_error();
    }

    pub(super) fn log(
        &self,
        result: media::Result<Outcome>,
        stage: Stage,
        stats: &Stats,
        capture: &Capture<'_>,
        produced: u32,
    ) -> Log {
        let (label, sectors) = description(result);
        let mut brief = String::<{ UsbLog::MAX_LINE_LEN }>::new();
        let summary = match self.transport {
            Some(Error::PacketTimeout { packet, status }) => {
                write!(
                    brief,
                    "HOST {} {packet} timeout 0x{status:02X}",
                    self.usb.phase
                )
            }
            _ => write!(brief, "HOST {label}"),
        };
        let mut text = Log::new();
        let title = if summary.is_ok() {
            brief.as_str()
        } else {
            "HOST See LOGS.TXT"
        };
        writeln!(text, "{title}").expect("one MIDI log line");

        // Formatting cannot delay a packet or a DAC refill here. Preserve
        // the short verdict even if future extra fields exhaust the budget.
        let prefix = text.len();
        let body = (|| {
            writeln!(
                text,
                "stage={stage:?} result={label} capacity_blocks={}",
                self.capacity
            )?;
            if let Some(n) = sectors
                && !matches!(result, Ok(Outcome::Root(_)))
            {
                writeln!(text, "take_frames={}", n.saturating_mul(128))?;
            }
            writeln!(
                text,
                "audio={} produced_frames={} fifo_peak={}/{FIFO_BLOCKS}",
                capture.failure.get().unwrap_or("no_error"),
                produced.saturating_mul(128),
                capture.peak.get()
            )?;
            writeln!(
                text,
                "prepare_ms={} prepare_writes={} prepare_max_io_ms={}",
                stats.prepare_ms, stats.prepare_writes, stats.prepare_max
            )?;
            writeln!(
                text,
                "record_ms={} confirmed_frames={} writes={} multi={} reads={} max_io_ms={}",
                stats.ms,
                stats.sectors.saturating_mul(128),
                stats.writes,
                stats.grouped,
                stats.reads,
                stats.longest
            )?;
            let usb = self.usb;
            if let Some(probe) = usb.bulk_in_probe {
                writeln!(
                    text,
                    "late_in={} last_extra_ms={} usb_frame_delta={:?}",
                    probe.late_packets, probe.observation_ms, probe.frames
                )?;
            }
            writeln!(
                text,
                "phase={} data_bytes={} packet_retries={} recoveries={}",
                usb.phase, usb.data_bytes, usb.packet_retries, usb.recoveries
            )?;
            if let Some(error) = self.transport {
                writeln!(text, "transport={error}")?;
            }
            if let Some(error) = self.driver {
                writeln!(text, "driver={error}")?;
            }
            if let Some(op) = self.longest {
                writeln!(text, "longest {op}")?;
            }
            writeln!(text, "Recent I/O, oldest first")?;
            for op in &self.recent {
                writeln!(text, "{op}")?;
            }
            Ok::<_, fmt::Error>(())
        })();
        if body.is_err() {
            text.truncate(prefix);
            text.push_str("Report too long\n").expect("short fallback");
        }
        text
    }
}

pub(super) struct Traced<'a, D> {
    pub(super) disk: D,
    pub(super) trace: &'a mut Trace,
}

impl<D: BlockDevice<Error = Error>> BlockDevice for Traced<'_, D> {
    type Error = Error;

    async fn num_blocks(&mut self) -> Result<u32, Error> {
        self.disk.num_blocks().await
    }

    async fn read_block(&mut self, lba: u32, dst: &mut Sector) -> Result<(), Error> {
        self.trace
            .observe("read", lba, 1, self.disk.read_block(lba, dst))
            .await
    }
}

// The read-only drive never implements these methods. Only an explicitly
// authorized write can reach either WRITE(10) or SYNCHRONIZE CACHE.
impl BlockWrite for Traced<'_, WritableDrive<'_, '_, '_>> {
    async fn write_block(&mut self, lba: u32, src: &Sector) -> Result<(), Error> {
        self.write_run(lba, core::slice::from_ref(src)).await
    }
}

impl Disk for Traced<'_, WritableDrive<'_, '_, '_>> {
    async fn write_run(&mut self, first: u32, data: &[Sector]) -> Result<(), Error> {
        self.trace
            .observe(
                "write",
                first,
                data.len() as u32,
                self.disk.write(first, data),
            )
            .await
    }

    async fn barrier(&mut self) -> media::Result<()> {
        self.trace
            .observe("flush", 0, 0, self.disk.flush())
            .await
            .map_err(|_| "Cache flush failed")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stick::Queue;

    #[test]
    fn failed_write_and_full_fifo_are_independent_observations() {
        // Either the data or status packet might still be pending.
        // These are synthetic endpoints with the same on-screen totals.
        let stats = Stats {
            sectors: 0,
            writes: 780,
            grouped: 151,
            reads: 16,
            longest: 501,
            ms: 7579,
            ..Stats::default()
        };
        let mut queue = Queue::new();
        let capture = Capture::new(&mut queue);
        capture.peak.set(FIFO_BLOCKS);
        capture.failure.set(Some("Audio FIFO full"));

        for (phase, packet, status, bytes) in
            [("OUT", "BULK OUT", 1, 64), ("CSW", "BULK IN", 32, 8192)]
        {
            let error = Error::PacketTimeout { packet, status };
            let mut trace = Trace {
                usb: Diagnostics {
                    phase,
                    data_bytes: bytes,
                    bulk_in_probe: Some(fm1::usb_host::BulkInProbe {
                        late_packets: 2,
                        observation_ms: 640,
                        frames: Some(640),
                    }),
                    ..Diagnostics::default()
                },
                transport: Some(error),
                ..Trace::default()
            };
            for lba in 0..12 {
                trace.remember(Operation {
                    kind: "read",
                    lba,
                    blocks: 1,
                    us: 50,
                    ok: true,
                });
            }
            let failed = trace.observe("write", 1234, 16, core::future::ready(Err(error)));
            assert_eq!(embassy_futures::block_on(failed), Err(error));
            let text = trace.log(Err("Write failed"), Stage::Record, &stats, &capture, 1024);
            let first = text.lines().next().unwrap();
            UsbLog::new().record(first).unwrap();
            assert_eq!(
                first,
                format!("HOST {phase} {packet} timeout 0x{status:02X}")
            );
            assert!(text.contains("stage=Record result=Write failed"));
            assert!(
                text.contains("audio=Audio FIFO full produced_frames=131072 fifo_peak=352/352")
            );
            assert!(text.contains(
                "record_ms=7579 confirmed_frames=0 writes=780 multi=151 reads=16 max_io_ms=501"
            ));
            assert!(text.contains(&format!("phase={phase} data_bytes={bytes} ")));
            assert!(text.contains("late_in=2 last_extra_ms=640 usb_frame_delta=Some(640)"));
            assert!(text.contains(&format!("driver={error}")));
            let (_, recent) = text.split_once("oldest first\n").unwrap();
            assert_eq!(recent.lines().count(), 8);
            assert!(recent.starts_with("read lba=5 "));
            assert!(recent.ends_with("write lba=1234 blocks=16 us=0 failed\n"));
        }
    }

    #[test]
    fn read_only_and_verified_results_do_not_claim_a_new_recording() {
        let trace = Trace::default();
        let mut queue = Queue::new();
        let capture = Capture::new(&mut queue);
        let report = |result| trace.log(Ok(result), Stage::Read, &Stats::default(), &capture, 0);
        let root = report(Outcome::Root(1234));
        assert!(root.starts_with("HOST FAT32 root OK\n"));
        assert!(!root.contains("take_frames"));
        let verified = report(Outcome::Verified(4096));
        assert!(verified.contains("take_frames=524288\n"));
        assert!(verified.contains("confirmed_frames=0 "));
    }
}
