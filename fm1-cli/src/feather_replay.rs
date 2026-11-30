//! Reconstruct snapshots from saved FM1-RXS1-FEATHER 1 serial transcripts.
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::{
    fs,
    io::{self, BufRead, BufReader, Write},
    path::Path,
};

const PROTOCOL: &str = "FM1-RXS1-FEATHER 1";
const ARENA: usize = 8192;
const BOUND: usize = 2048;

type Case = (u8, u8, usize, u8, u8);

fn invalid(message: impl ToString) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.to_string())
}

#[derive(Deserialize, Serialize)]
struct Trial {
    token: u32,
    max: u8,
    fill: u8,
    length: usize,
    bad_crc: u8,
    recover: u8,
    ready: u32,
    count: u32,
    irq: u32,
    high: isize,
    first_guard: isize,
    prefix: usize,
    outcome: String,
    #[serde(flatten)]
    extra: Map<String, Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    snapshot: Option<String>,
}

impl Trial {
    fn parse(line: &str) -> io::Result<Self> {
        let mut fields = line.split_ascii_whitespace();
        let token: u32 = fields
            .next()
            .ok_or_else(|| invalid("missing token"))?
            .parse()
            .map_err(invalid)?;
        let outcome = fields
            .next_back()
            .ok_or_else(|| invalid("missing verdict"))?;
        let mut row = Map::new();
        for field in fields {
            let (name, val) = field
                .split_once('=')
                .ok_or_else(|| invalid("malformed trial field"))?;
            let radix = if matches!(name, "max" | "fill") {
                16
            } else {
                10
            };
            let value = i64::from_str_radix(val, radix).map_err(invalid)?;
            if row.insert(name.to_owned(), value.into()).is_some() {
                return Err(invalid("duplicate trial field"));
            }
        }
        row.insert("token".into(), token.into());
        row.insert("outcome".into(), outcome.into());
        let trial: Self = serde_json::from_value(Value::Object(row))?;
        if trial.length > 4096 {
            return Err(invalid("invalid capture length"));
        }
        Ok(trial)
    }

    fn validate(&self, data: &[u8]) -> io::Result<()> {
        if data.len() != ARENA {
            return Err(invalid(format!(
                "token {} has {} snapshot bytes",
                self.token,
                data.len()
            )));
        }
        let high = data.iter().rposition(|&b| b != self.fill);
        let guard = data
            .iter()
            .enumerate()
            .skip(BOUND)
            .find(|&(_, &b)| b != self.fill)
            .map(|(i, _)| i);
        // The archived payload's deterministic reference sequence excludes both sentinel bytes.
        let mut state = 0x3191_d29fu32;
        let prefix = data[..self.length]
            .iter()
            .take_while(|&&byte| {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                let sample = (state >> 8).to_le_bytes()[0];
                byte == match sample {
                    0xa5 => 0xa4,
                    0x5a => 0x5b,
                    b => b,
                }
            })
            .count();
        let offset = |i: Option<usize>| i.and_then(|n| isize::try_from(n).ok()).unwrap_or(-1);
        if (self.high, self.first_guard, self.prefix) != (offset(high), offset(guard), prefix) {
            return Err(invalid(
                "snapshot disagrees with recorded footprint or prefix",
            ));
        }
        let verdict = if self.length == 0 && (high.is_some() || self.ready != 0 || self.irq != 0) {
            "inconclusive"
        } else if guard.is_some() {
            "guard-changed"
        } else if self.recover != 0 && (prefix != 64 || self.ready != 1 || self.count != 64) {
            "recovery-failed"
        } else if self.length != 0
            && (prefix < 16 || (self.max == 255 && self.length == 69 && prefix != 69))
        {
            "no-payload-witness"
        } else {
            "observed"
        };
        if verdict != self.outcome {
            return Err(invalid("snapshot disagrees with recorded verdict"));
        }
        Ok(())
    }

    fn case(&self) -> Case {
        (self.fill, self.max, self.length, self.bad_crc, self.recover)
    }
}

fn schedule() -> Vec<Case> {
    let mut cases = Vec::new();
    for fill in [0xa5, 0x5a] {
        for max in [0xff, 0x40, 8, 9] {
            let mut case = |len, bad, recovery| cases.push((fill, max, len, bad, recovery));
            case(0, 0, 0);
            case(64, 0, 1);
            if max == 0xff {
                case(69, 0, 0);
            }
            for len in [1023, 2047, 2048, 2049, 3072, 4096] {
                case(len, 0, 0);
                if matches!(len, 2049 | 4096) {
                    case(len, 1, 0);
                }
            }
            case(64, 0, 1);
        }
    }
    cases
}

#[derive(Serialize)]
struct Report<'a> {
    board_revision: &'a str,
    protocol: &'static str,
    trials: Vec<Trial>,
    #[serde(skip_serializing_if = "Option::is_none")]
    started: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    fixture_summary: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    schedule_complete: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    all_observed: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

struct Capture<'a> {
    out: &'a Path,
    report: Report<'a>,
    trial: Option<Trial>,
    data: Vec<u8>,
}

impl Capture<'_> {
    fn save_report(&self) -> io::Result<()> {
        let mut f = tempfile::NamedTempFile::new_in(self.out)?;
        serde_json::to_writer_pretty(&mut f, &self.report)?;
        f.persist(self.out.join("report.json"))?;
        Ok(())
    }

    fn finish_trial(&mut self) -> io::Result<()> {
        let Some(mut trial) = self.trial.take() else {
            return Ok(());
        };
        trial.validate(&self.data)?;
        let index = self
            .report
            .trials
            .len()
            .checked_add(1)
            .ok_or_else(|| invalid("too many trials"))?;
        let name = format!("trial-{index:03}.bin");
        fs::write(self.out.join(&name), &self.data)?;
        self.data.clear();
        trial.snapshot = Some(name);
        println!(
            "{index:03} max={:#04x} n={} high={} guard={} {}",
            trial.max, trial.length, trial.high, trial.first_guard, trial.outcome
        );
        self.report.trials.push(trial);
        self.save_report()
    }

    fn page(&mut self, line: &str) -> io::Result<()> {
        let mut words = line.split_ascii_whitespace();
        let (Some(token), Some(off), Some(hex), None) =
            (words.next(), words.next(), words.next(), words.next())
        else {
            return Err(invalid("malformed page"));
        };
        if self.trial.as_ref().map(|t| t.token) != Some(token.parse().map_err(invalid)?)
            || self.data.len() != off.parse::<usize>().map_err(invalid)?
            || self.data.len() >= ARENA
            || hex.len() != 128
            || !hex
                .bytes()
                .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
        {
            return Err(invalid("out-of-order, short or stale snapshot page"));
        }
        for pair in hex.as_bytes().as_chunks::<2>().0 {
            self.data.push(
                u8::from_str_radix(core::str::from_utf8(pair).map_err(invalid)?, 16)
                    .map_err(invalid)?,
            );
        }
        Ok(())
    }

    fn read(&mut self, input: impl BufRead) -> io::Result<bool> {
        let mut log = fs::File::create(self.out.join("serial.log"))?;
        for line in input.lines() {
            let line = line?;
            let line = line.trim();
            writeln!(log, "{line}")?;
            if let Some(identity) = line.strip_prefix("BEGIN ") {
                if self.report.started.is_some() || identity != PROTOCOL {
                    return Err(invalid("unexpected fixture identity or restart"));
                }
                self.report.started = Some(true);
            } else if let Some(row) = line.strip_prefix("TRIAL ") {
                if self.report.started.is_none() {
                    return Err(invalid("missing fixture identity"));
                }
                self.finish_trial()?;
                self.trial = Some(Trial::parse(row)?);
            } else if let Some(row) = line.strip_prefix("PAGE ") {
                self.page(row)?;
            } else if line.starts_with("END ") {
                if self.report.started.is_none() {
                    return Err(invalid("missing fixture identity"));
                }
                self.finish_trial()?;
                let complete = self.report.trials.iter().map(Trial::case).eq(schedule());
                let observed = complete
                    && line == "END observed"
                    && self.report.trials.iter().all(|t| t.outcome == "observed");
                self.report.fixture_summary = Some(line.into());
                self.report.schedule_complete = Some(complete);
                self.report.all_observed = Some(observed);
                return Ok(observed);
            }
        }
        Err(invalid("missing END"))
    }
}

pub(crate) fn run(log: &Path, out: &Path, board: &str) -> io::Result<()> {
    let input = BufReader::new(fs::File::open(log)?);
    fs::create_dir(out)?;
    let mut capture = Capture {
        out,
        report: Report {
            board_revision: board,
            protocol: PROTOCOL,
            trials: Vec::new(),
            started: None,
            fixture_summary: None,
            schedule_complete: None,
            all_observed: None,
            error: None,
        },
        trial: None,
        data: Vec::new(),
    };
    let result = capture.read(input);
    if let Err(e) = &result {
        capture.report.error = Some(e.to_string());
    }
    capture.save_report()?;
    if result? {
        Ok(())
    } else {
        Err(invalid("Feather capture incomplete or requires review"))
    }
}
