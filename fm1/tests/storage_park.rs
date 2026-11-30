//! Explore both CPUs' ordered SRAM accesses, including timeouts, late entry
//! into the park routine and a single bad bit on any CPU1 request-word read.
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
enum Cpu0 {
    Drain,
    Request,
    Wait,
    Off,
    Release,
}
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
enum Cpu1 {
    Xip,
    Enter,
    Ack,
    Parked,
    Withdraw,
    Recheck,
}
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
struct State {
    cpu0: Cpu0,
    cpu1: Cpu1,
    request: u32,
    ack: bool,
}

fn safe(recheck: bool, token: u32) -> bool {
    let initial = State {
        cpu0: Cpu0::Drain,
        cpu1: Cpu1::Xip,
        request: 0,
        ack: false,
    };
    let mut seen = HashSet::new();
    let mut work = vec![initial];
    let mut reached_off = false;
    while let Some(s) = work.pop() {
        if !seen.insert(s) {
            continue;
        }
        match s.cpu0 {
            Cpu0::Drain if !s.ack => work.push(State {
                cpu0: Cpu0::Request,
                ..s
            }),
            Cpu0::Request => work.push(State {
                cpu0: Cpu0::Wait,
                request: token,
                ..s
            }),
            Cpu0::Wait => {
                work.push(State {
                    cpu0: Cpu0::Release,
                    ..s
                }); // timeout
                if s.ack {
                    work.push(State {
                        cpu0: Cpu0::Off,
                        ..s
                    });
                }
            }
            Cpu0::Off => {
                reached_off = true;
                if matches!(s.cpu1, Cpu1::Xip | Cpu1::Enter) {
                    return false;
                }
                work.push(State {
                    cpu0: Cpu0::Release,
                    ..s
                });
            }
            Cpu0::Release => work.push(State {
                cpu0: Cpu0::Drain,
                request: 0,
                ..s
            }),
            Cpu0::Drain => (),
        }
        let can_read = |word: u32| (s.request ^ word).count_ones() <= 1;
        match s.cpu1 {
            Cpu1::Xip if can_read(token) => work.push(State {
                cpu1: Cpu1::Enter,
                ..s
            }),
            Cpu1::Enter => work.push(State {
                cpu1: Cpu1::Ack,
                ..s
            }),
            Cpu1::Ack => work.push(State {
                cpu1: Cpu1::Parked,
                ack: true,
                ..s
            }),
            Cpu1::Parked if can_read(0) => work.push(State {
                cpu1: Cpu1::Withdraw,
                ..s
            }),
            Cpu1::Withdraw => work.push(State {
                cpu1: if recheck { Cpu1::Recheck } else { Cpu1::Xip },
                ack: false,
                ..s
            }),
            Cpu1::Recheck => {
                if can_read(0) {
                    work.push(State {
                        cpu1: Cpu1::Xip,
                        ..s
                    });
                }
                // Even an idle (zero) word can read nonzero after a one-bit error.
                work.push(State {
                    cpu1: Cpu1::Ack,
                    ..s
                });
            }
            Cpu1::Xip | Cpu1::Parked => (),
        }
    }
    assert!(reached_off, "model never disabled flash");
    true
}

#[test]
fn both_cores_stay_in_sram_while_flash_is_off() {
    assert!(safe(true, 0x5041_524b));
    assert!(
        !safe(false, 0x5041_524b),
        "missed a stale acknowledgement on retry"
    );
    assert!(!safe(true, 1), "missed a one-bit false release");
}
