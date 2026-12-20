//! Host compatibility checks (ADR 0016): the output must not depend on how the host cuts the
//! audio into blocks. Test-only.
//!
//! Each run drives the engine the way `OpenFlanger::process` does: per host block, the block
//! settings and the transport at the block's first sample, then one call per sample frame.

use crate::flanger::{BlockSettings, Flanger, Mode, SampleSettings, Sweep};
use crate::lfo::{Division, Rate, Shape, Transport};

const SR: f32 = 48_000.0;
const BLOCKS: [usize; 9] = [1, 7, 64, 100, 441, 480, 512, 1024, 4096];
/// A synced LFO is re-locked to the song position every block, which differs from stepping it
/// sample by sample only by rounding.
const TOLERANCE: f32 = 1e-4;
const TEMPO: f64 = 123.0;

/// A second of a decaying chord, the right channel a little different.
fn input(frames: usize, sample_rate: f32) -> Vec<[f32; 2]> {
    use std::f32::consts::TAU;
    (0..frames)
        .map(|n| {
            let t = n as f32 / sample_rate;
            let env = 0.4 * (-t / 0.5).exp();
            let l = env * ((TAU * 110.0 * t).sin() + (TAU * 1_390.0 * t).sin());
            let r = env * ((TAU * 165.0 * t).sin() + (TAU * 6_100.0 * t).sin());
            [l, r]
        })
        .collect()
}

fn settings() -> SampleSettings {
    SampleSettings { manual_ms: 0.3, depth_ms: 4.0, feedback: 0.8, mix: 0.5, output_gain: 1.0 }
}

/// `playing` is the song position in beats at the first frame, or `None` when stopped.
fn run(block: &BlockSettings, sample_rate: f32, host_block: usize, tempo: Option<f64>, playing: Option<f64>) -> Vec<[f32; 2]> {
    let audio = input(sample_rate as usize, sample_rate);
    let mut engine = Flanger::new(sample_rate);
    let mut out = Vec::with_capacity(audio.len());
    for (index, chunk) in audio.chunks(host_block).enumerate() {
        let seconds = (index * host_block) as f64 / sample_rate as f64;
        let transport = Transport {
            playing: playing.is_some(),
            tempo,
            pos_beats: playing.map(|start| start + seconds * tempo.unwrap_or(120.0) / 60.0),
        };
        engine.set_block(block, &transport);
        for frame in chunk {
            let mut o = [0.0; 2];
            engine.process(&settings(), frame, &mut o);
            out.push(o);
        }
    }
    out
}

fn max_diff(a: &[[f32; 2]], b: &[[f32; 2]]) -> f32 {
    a.iter().zip(b).flat_map(|(x, y)| (0..2).map(move |c| (x[c] - y[c]).abs())).fold(0.0, f32::max)
}

fn blocks() -> [BlockSettings; 4] {
    let base = BlockSettings { stereo_phase: 0.25, rate: Rate::Hz(3.0), ..Default::default() };
    [
        base,
        BlockSettings { mode: Mode::ThroughZero, invert: true, sweep: Sweep::Log, ..base },
        BlockSettings { rate: Rate::Sync(Division::Quarter), shape: Shape::Sine, ..base },
        BlockSettings { rate: Rate::Sync(Division::Bar1), mode: Mode::ThroughZero, sweep: Sweep::Log, ..base },
    ]
}

#[test]
fn the_output_does_not_depend_on_the_host_block_size() {
    for block in blocks() {
        for playing in [None, Some(0.0), Some(7.25)] {
            let reference = run(&block, SR, SR as usize, Some(TEMPO), playing);
            for host_block in BLOCKS {
                let d = max_diff(&reference, &run(&block, SR, host_block, Some(TEMPO), playing));
                assert!(d < TOLERANCE, "{block:?}, playing {playing:?}, host block {host_block}: max |diff| {d:e}");
            }
        }
    }
}

#[test]
fn common_sample_rates_and_a_host_without_a_tempo_give_a_finite_signal() {
    for sample_rate in [44_100.0, 48_000.0, 88_200.0, 96_000.0, 192_000.0] {
        for block in blocks() {
            let out = run(&block, sample_rate, 512, None, None);
            assert!(out.iter().flatten().all(|x| x.is_finite()), "{sample_rate} Hz");
            assert!(out.iter().flatten().any(|x| x.abs() > 0.01), "{sample_rate} Hz: silent");
        }
    }
}
