use crate::{
    Elf, Result,
    machine::{Memory, RETURN, Region, STACK},
    symbol,
};
use fm1_core::Cpu;

// Reproducible samples independent of the host's native endianness.
struct Samples(u32);
impl Samples {
    fn next(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0
    }
}

#[derive(Clone, Copy)]
enum Kernel {
    Mono16,
    Stereo16,
    Stereo23,
    Planar23,
}

// The packed AC791N operations and halfword move used by kernels.S are absent from fm1-core.
// The operands come from the linked instruction. Both lanes read their sources
// before either destination is written, including when a source aliases it.
fn step(cpu: &mut Cpu, mem: &mut Memory) -> Result<()> {
    let op = mem.code_word(cpu.pc);
    let d = (op >> 28) as usize;
    let a = (op >> 20 & 15) as usize;
    let b = (op >> 24 & 15) as usize;
    let modeled = match op & 0x000f_ffff {
        0x0000_e579 | 0x0002_e579 => {
            let sample = cpu.regs[a];
            let gain = cpu.regs[b];
            let high = if op & (2 << 16) == 0 {
                sample
            } else {
                sample >> 16
            };
            cpu.regs[d] = (i32::from(sample as i16) * i32::from(gain as i16)) as u32;
            cpu.regs[d + 1] = (i32::from(high as i16) * i32::from((gain >> 16) as i16)) as u32;
            true
        }
        0x0002_e449 => {
            let pair: [u32; 2] = core::array::from_fn(|i| {
                (cpu.regs[a + i] as i32).saturating_add(cpu.regs[b + i] as i32) as u32
            });
            cpu.regs[d..d + 2].copy_from_slice(&pair);
            true
        }
        _ if op & 0x00ff_ffff == 0x0080_e068 => {
            cpu.regs[d] = (cpu.regs[d] & 0xffff) | (cpu.regs[b] << 16);
            true
        }
        _ => false,
    };
    mem.modeled_pc = modeled.then_some(cpu.pc);
    cpu.step(mem)
        .map_err(|e| format!("mixer at {:#x}, instruction {op:#010x}: {e:?}", cpu.pc).into())
}

fn case(
    mem: &mut Memory,
    entry: u32,
    kernel: Kernel,
    frames: usize,
    offset: u32,
    gains: [i16; 2],
    rng: &mut Samples,
) -> Result<()> {
    let pcm = matches!(kernel, Kernel::Mono16 | Kernel::Stereo16);
    let mono = matches!(kernel, Kernel::Mono16);
    let planar = matches!(kernel, Kernel::Planar23);
    let dest = 0x3_0000 + offset * 4;
    let src = 0x2_0000 + offset * if pcm { 2 } else { 4 };
    let right = if offset == 0 { 0x2_8000 } else { src };
    let edges = if pcm {
        [i16::MIN as i32, i16::MAX as i32, 0, -1, 1]
    } else {
        [i32::MIN, i32::MAX, 0, -1, 1]
    };
    let samples: Vec<i32> = (0..frames * if mono { 1 } else { 2 })
        .map(|i| {
            if i < 8 {
                edges[i % 5]
            } else if pcm {
                rng.next() as i16 as i32
            } else {
                rng.next() as i32
            }
        })
        .collect();
    let mut out = Vec::new();
    let mut expected = Vec::new();
    for i in 0..frames * 2 {
        let init = match rng.next() % 6 {
            0 => i32::MIN,
            1 => i32::MAX,
            2 => 1,
            3 => -1,
            4 => 0,
            _ => rng.next() as i32,
        };
        out.extend(init.to_le_bytes());
        let sample = samples[if mono {
            i / 2
        } else if planar && src == right {
            i & !1
        } else {
            i
        }];
        let add = if pcm {
            (sample * i32::from(gains[i % 2])) >> 6
        } else {
            sample
        };
        expected.extend(init.saturating_add(add).to_le_bytes());
    }
    mem.data.clear();
    mem.data.push(Region {
        start: dest,
        data: out,
        writable: true,
    });
    if planar {
        for (ch, base) in [(0, src), (1, right)] {
            if ch == 1 && src == right {
                continue;
            }
            mem.data.push(Region {
                start: base,
                data: samples
                    .iter()
                    .skip(ch)
                    .step_by(2)
                    .flat_map(|s| s.to_le_bytes())
                    .collect(),
                writable: false,
            });
        }
    } else {
        let data = if pcm {
            samples
                .iter()
                .flat_map(|&s| (s as i16).to_le_bytes())
                .collect()
        } else {
            samples.iter().flat_map(|s| s.to_le_bytes()).collect()
        };
        mem.data.push(Region {
            start: src,
            data,
            writable: false,
        });
    }
    mem.data.push(Region {
        start: STACK - 64,
        data: vec![0; 64],
        writable: true,
    });
    let mut cpu = Cpu::new(entry);
    cpu.sp = STACK;
    cpu.rets = RETURN;
    let packed = u32::from(gains[0] as u16) | (u32::from(gains[1] as u16) << 16);
    cpu.regs[..4].copy_from_slice(&[
        dest,
        src,
        frames as u32,
        if planar { right } else { packed },
    ]);
    let saved: [u32; 12] = core::array::from_fn(|_| rng.next());
    cpu.regs[4..].copy_from_slice(&saved);
    for _ in 0..128 + 32 * frames {
        if cpu.pc == RETURN {
            break;
        }
        step(&mut cpu, mem)?;
    }
    assert_eq!(cpu.pc, RETURN, "mixer exceeded instruction budget");
    assert_eq!(cpu.sp, STACK);
    assert_eq!(cpu.regs[4..], saved);
    assert_eq!(
        mem.data[0].data, expected,
        "{frames} frames, offset {offset}, gains {gains:?}"
    );
    Ok(())
}

pub fn check(elf: &Elf<'_>) -> Result<()> {
    let mut mem = Memory::new(elf)?;
    let mut rng = Samples(0xdd5b14);
    let mut cases = 0;
    for (name, kernel) in [
        ("mono_i16", Kernel::Mono16),
        ("stereo_i16", Kernel::Stereo16),
        ("stereo_q23", Kernel::Stereo23),
        ("planar_q23", Kernel::Planar23),
    ] {
        let entry = symbol(elf, &format!("fm1_audio_mix_v1_{name}"))?;
        for frames in [
            0, 1, 2, 7, 15, 16, 17, 30, 31, 32, 33, 63, 64, 65, 127, 128, 129, 255, 256, 257,
        ] {
            for offset in [0, 1] {
                for gains in [[16384, 16384], [-32768, 32767], [0, -1], [4251, -7160]] {
                    case(&mut mem, entry, kernel, frames, offset, gains, &mut rng)?;
                    cases += 1;
                }
            }
        }
    }
    println!("Checked {cases} mixer cases against scalar arithmetic");
    Ok(())
}
