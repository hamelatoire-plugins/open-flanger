//! The flanger engine: one short delay line per channel, read at a delay the LFO sweeps up from
//! the manual delay (ADR 0004), with feedback through a high-cut and a soft clip, an optional
//! fixed reference tap for through-zero flanging (ADR 0006), then the dry/wet mix and output
//! gain.

use crate::delay::{flush, DelayLine, OnePoleLowPass};
use crate::lfo::{shape_value, Lfo, Rate, Shape, Transport};

pub const MAX_CHANNELS: usize = 2;
/// The shortest delay the sweep can reach, in ms.
pub const MIN_DELAY_MS: f32 = 0.1;
pub const MAX_MANUAL_MS: f32 = 5.0;
pub const MAX_DEPTH_MS: f32 = 5.0;
pub const MAX_FEEDBACK: f32 = 0.9;
/// The high-cut inside the feedback loop: high enough to keep the flanger's bright resonances,
/// low enough that the top octave doesn't ring.
const FEEDBACK_HIGH_CUT_HZ: f32 = 12_000.0;
/// How fast a switch of mode or polarity crossfades.
const SWITCH_MS: f32 = 20.0;

/// How the LFO's value maps to delay (ADR 0017).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sweep {
    /// Evenly in milliseconds.
    Linear,
    /// Evenly in octaves of delay, so the notches move at an even pace in pitch.
    Log,
}

impl Sweep {
    /// 0 for linear, 1 for log, the value the engine ramps between.
    pub fn amount(self) -> f32 {
        match self {
            Self::Linear => 0.0,
            Self::Log => 1.0,
        }
    }
}

/// How the wet signal is made (ADR 0006).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// The swept tap against the dry signal.
    Flange,
    /// The swept tap against a fixed reference tap in the middle of the sweep, so the delay
    /// between them passes through zero.
    ThroughZero,
}

/// The longest delay any tap can reach, in ms.
pub fn longest_delay_ms() -> f32 {
    MAX_MANUAL_MS + MAX_DEPTH_MS
}

/// The swept tap's delay in ms for an LFO value of -1 to 1: from the manual delay up by the depth,
/// along a straight line or a log curve. `log` is 0 for linear and 1 for log, and anywhere between
/// while the engine crossfades a switch. `manual_ms` must be above 0.
pub fn swept_delay_ms(manual_ms: f32, depth_ms: f32, lfo: f32, log: f32) -> f32 {
    let at = 0.5 * (lfo + 1.0);
    let linear = manual_ms + depth_ms * at;
    if log <= 0.0 {
        return linear;
    }
    let exponential = manual_ms * (1.0 + depth_ms / manual_ms).powf(at);
    linear + log * (exponential - linear)
}

/// The through-zero reference tap's delay in ms: the middle of the sweep.
pub fn reference_delay_ms(manual_ms: f32, depth_ms: f32, log: f32) -> f32 {
    swept_delay_ms(manual_ms, depth_ms, 0.0, log)
}

fn feedback_high_cut_coef(sample_rate: f32) -> f32 {
    1.0 - (-std::f32::consts::TAU * FEEDBACK_HIGH_CUT_HZ.min(sample_rate * 0.45) / sample_rate).exp()
}

/// The gain of the whole effect at `freq_hz`, for the editor's response view: the comb filter
/// the taps make with the dry signal and the feedback through its high-cut, leaving out the soft
/// clip (linear at low levels). `reference_ms` is the through-zero tap, or `None` in Flange mode.
pub fn magnitude(freq_hz: f32, sample_rate: f32, swept_ms: f32, reference_ms: Option<f32>, invert: bool, feedback: f32, mix: f32) -> f32 {
    let w = std::f32::consts::TAU * freq_hz / sample_rate;
    let tap = |ms: f32| {
        let phase = -w * ms * 0.001 * sample_rate;
        (phase.cos(), phase.sin())
    };
    let pol = if invert { -1.0 } else { 1.0 };
    let swept = tap(swept_ms);
    // The loop's gain G and the wet tap's gain T, as complex numbers.
    let (g, t) = match reference_ms {
        None => (swept, (pol * swept.0, pol * swept.1)),
        Some(r) => {
            let r = tap(r);
            ((0.5 * (r.0 + swept.0), 0.5 * (r.1 + swept.1)), (0.5 * (r.0 + pol * swept.0), 0.5 * (r.1 + pol * swept.1)))
        }
    };
    // The loop's high-cut, a / (1 - (1 - a) z^-1), is part of G.
    let a = feedback_high_cut_coef(sample_rate);
    let lp_den = (1.0 - (1.0 - a) * w.cos(), (1.0 - a) * w.sin());
    let lp_sq = lp_den.0 * lp_den.0 + lp_den.1 * lp_den.1;
    let lp = (a * lp_den.0 / lp_sq, -a * lp_den.1 / lp_sq);
    let g = (g.0 * lp.0 - g.1 * lp.1, g.0 * lp.1 + g.1 * lp.0);
    // wet = T / (1 - fb G)
    let den = (1.0 - feedback * g.0, -feedback * g.1);
    let den_sq = den.0 * den.0 + den.1 * den.1;
    let wet = ((t.0 * den.0 + t.1 * den.1) / den_sq, (t.1 * den.0 - t.0 * den.1) / den_sq);
    let re = (1.0 - mix) + mix * wet.0;
    let im = mix * wet.1;
    (re * re + im * im).sqrt()
}

/// A tanh-like soft clip with unity slope at zero, which keeps the feedback loop bounded.
#[inline]
pub fn soft_clip(x: f32) -> f32 {
    let x = x.clamp(-3.0, 3.0);
    (x * (27.0 + x * x) / (27.0 + 9.0 * x * x)).clamp(-1.0, 1.0)
}

/// The settings that change only between blocks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BlockSettings {
    pub mode: Mode,
    pub shape: Shape,
    pub sweep: Sweep,
    pub rate: Rate,
    /// How far ahead the right channel's LFO runs of the left's, 0 to 0.5 of a cycle.
    pub stereo_phase: f32,
    /// Flips the swept tap's polarity in the wet signal.
    pub invert: bool,
}

impl Default for BlockSettings {
    fn default() -> Self {
        Self { mode: Mode::Flange, shape: Shape::Triangle, sweep: Sweep::Linear, rate: Rate::Hz(1.0), stereo_phase: 0.0, invert: false }
    }
}

/// The settings that are smoothed, so they can change every sample.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SampleSettings {
    /// The bottom of the sweep, in ms.
    pub manual_ms: f32,
    /// How far the LFO sweeps the delay up, in ms.
    pub depth_ms: f32,
    /// -0.9 to 0.9.
    pub feedback: f32,
    /// 0 is dry, 1 is wet.
    pub mix: f32,
    /// Linear.
    pub output_gain: f32,
}

impl Default for SampleSettings {
    fn default() -> Self {
        Self { manual_ms: 1.0, depth_ms: 0.0, feedback: 0.0, mix: 1.0, output_gain: 1.0 }
    }
}

/// Where the taps are, for the editor.
#[derive(Clone, Copy, Debug, Default)]
pub struct Frame {
    /// The swept tap's delay on each channel, in ms.
    pub delay_ms: [f32; MAX_CHANNELS],
    /// The through-zero reference tap's delay, in ms.
    pub reference_ms: f32,
    /// The LFO's phase on each channel, 0 to 1.
    pub phase: [f32; MAX_CHANNELS],
}

pub struct Flanger {
    sample_rate: f32,
    block: BlockSettings,
    lfo: Lfo,
    lines: [DelayLine; MAX_CHANNELS],
    feedback_filter: [OnePoleLowPass; MAX_CHANNELS],
    /// 0 in Flange mode, 1 in Through-zero, ramping between them.
    through_zero: f32,
    /// 0 for the linear sweep, 1 for the log one, ramping between them.
    log: f32,
    /// The swept tap's polarity, 1 or -1, ramping between them.
    polarity: f32,
    switch_step: f32,
    /// Set by `reset`: the next block jumps straight to its mode and polarity.
    settle: bool,
}

impl Flanger {
    pub fn new(sample_rate: f32) -> Self {
        let max_delay = (longest_delay_ms() * 0.001 * sample_rate).ceil() as usize + 4;
        let fb = OnePoleLowPass::new(FEEDBACK_HIGH_CUT_HZ.min(sample_rate * 0.45), sample_rate);
        Self {
            sample_rate,
            block: BlockSettings::default(),
            lfo: Lfo::default(),
            lines: [DelayLine::new(max_delay), DelayLine::new(max_delay)],
            feedback_filter: [fb; MAX_CHANNELS],
            through_zero: 0.0,
            log: 0.0,
            polarity: 1.0,
            switch_step: 1.0 / (SWITCH_MS * 0.001 * sample_rate),
            settle: true,
        }
    }

    pub fn sample_rate(&self) -> f32 {
        self.sample_rate
    }

    pub fn set_block(&mut self, settings: &BlockSettings, transport: &Transport) {
        self.block = BlockSettings { stereo_phase: settings.stereo_phase.clamp(0.0, 0.5), ..*settings };
        self.lfo.begin_block(self.block.rate, transport, true, self.sample_rate);
        if self.settle {
            self.settle = false;
            self.through_zero = self.through_zero_target();
            self.polarity = self.polarity_target();
            self.log = self.block.sweep.amount();
        }
    }

    fn through_zero_target(&self) -> f32 {
        if self.block.mode == Mode::ThroughZero {
            1.0
        } else {
            0.0
        }
    }

    fn polarity_target(&self) -> f32 {
        if self.block.invert {
            -1.0
        } else {
            1.0
        }
    }

    pub fn reset(&mut self) {
        self.lfo.reset();
        for line in &mut self.lines {
            line.reset();
        }
        for filter in &mut self.feedback_filter {
            filter.reset();
        }
        self.settle = true;
    }

    /// The LFO's phase now, 0 to 1.
    pub fn lfo_phase(&self) -> f64 {
        self.lfo.phase()
    }

    /// Processes one sample frame: `input` and `output` have one value per channel (one or
    /// two). Non-finite input is treated as silence.
    pub fn process(&mut self, s: &SampleSettings, input: &[f32], output: &mut [f32]) -> Frame {
        let channels = input.len().min(output.len()).min(MAX_CHANNELS);
        let block = self.block;
        let phase = self.lfo.advance();
        let feedback = if s.feedback.is_finite() { s.feedback.clamp(-MAX_FEEDBACK, MAX_FEEDBACK) } else { 0.0 };
        let manual_ms = if s.manual_ms.is_finite() { s.manual_ms.clamp(MIN_DELAY_MS, MAX_MANUAL_MS) } else { MIN_DELAY_MS };
        let depth_ms = if s.depth_ms.is_finite() { s.depth_ms.clamp(0.0, MAX_DEPTH_MS) } else { 0.0 };
        let mix = if s.mix.is_finite() { s.mix.min(1.0) } else { 0.0 };

        // Ramp the mode and polarity towards their settings, so switching never clicks.
        let tz_target = self.through_zero_target();
        self.through_zero += (tz_target - self.through_zero).clamp(-self.switch_step, self.switch_step);
        let pol_target = self.polarity_target();
        self.polarity += (pol_target - self.polarity).clamp(-2.0 * self.switch_step, 2.0 * self.switch_step);
        self.log += (block.sweep.amount() - self.log).clamp(-self.switch_step, self.switch_step);
        let (tz, pol, log) = (self.through_zero, self.polarity, self.log);

        let reference_ms = reference_delay_ms(manual_ms, depth_ms, log);
        let samples_per_ms = self.sample_rate / 1000.0;
        let mut frame = Frame { reference_ms, ..Frame::default() };
        let mut wet = [0.0f32; MAX_CHANNELS];
        let mut dry = [0.0f32; MAX_CHANNELS];
        for c in 0..channels {
            let x = if input[c].is_finite() { input[c] } else { 0.0 };
            dry[c] = x;
            let p = phase + c as f64 * block.stereo_phase as f64;
            let ms = swept_delay_ms(manual_ms, depth_ms, shape_value(block.shape, p), log);
            frame.delay_ms[c] = ms;
            frame.phase[c] = p.rem_euclid(1.0) as f32;
            // The taps are read before this sample goes in, so they're one sample nearer in the
            // line than their delay, and the feedback loop is exactly as long as the delay.
            let swept = self.lines[c].read(ms * samples_per_ms - 1.0);
            let (loop_signal, w) = if tz > 0.0 {
                let reference = self.lines[c].read(reference_ms * samples_per_ms - 1.0);
                let tz_loop = 0.5 * (reference + swept);
                let tz_wet = 0.5 * (reference + pol * swept);
                (swept + tz * (tz_loop - swept), pol * swept + tz * (tz_wet - pol * swept))
            } else {
                (swept, pol * swept)
            };
            let fed_back = soft_clip(self.feedback_filter[c].process(loop_signal));
            self.lines[c].push(flush(x + feedback * fed_back));
            wet[c] = w;
        }
        for c in 0..channels {
            // At mix 0 the dry signal goes through untouched, bit for bit.
            let mixed = if mix <= 0.0 { dry[c] } else { dry[c] + mix * (wet[c] - dry[c]) };
            output[c] = mixed * s.output_gain;
        }
        frame
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lfo::Division;

    const SR: f32 = 48_000.0;

    fn noise(len: usize, seed: u32) -> Vec<f32> {
        let mut state = seed.max(1);
        (0..len)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                (state >> 8) as f32 / (1u32 << 24) as f32 * 2.0 - 1.0
            })
            .collect()
    }

    fn sine(freq: f32, amplitude: f32, len: usize) -> Vec<f32> {
        (0..len).map(|i| amplitude * (std::f32::consts::TAU * freq * i as f32 / SR).sin()).collect()
    }

    /// Runs a stereo signal (the same on both sides, or `right` when given) through.
    fn run(flanger: &mut Flanger, s: &SampleSettings, left: &[f32], right: Option<&[f32]>) -> (Vec<f32>, Vec<f32>) {
        let mut out = (Vec::with_capacity(left.len()), Vec::with_capacity(left.len()));
        for (i, &l) in left.iter().enumerate() {
            let r = right.map_or(l, |r| r[i]);
            let mut o = [0.0; 2];
            flanger.process(s, &[l, r], &mut o);
            out.0.push(o[0]);
            out.1.push(o[1]);
        }
        out
    }

    fn flanger(block: BlockSettings) -> Flanger {
        let mut f = Flanger::new(SR);
        f.set_block(&block, &Transport::default());
        f
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt()
    }

    const MODES: [Mode; 2] = [Mode::Flange, Mode::ThroughZero];

    #[test]
    fn both_sweeps_reach_the_same_ends() {
        for (manual, depth) in [(0.1, 5.0), (5.0, 5.0), (1.0, 0.0)] {
            for log in [0.0, 1.0] {
                assert!((swept_delay_ms(manual, depth, -1.0, log) - manual).abs() < 1e-5);
                assert!((swept_delay_ms(manual, depth, 1.0, log) - (manual + depth)).abs() < 1e-5);
            }
        }
    }

    #[test]
    fn the_log_sweep_moves_evenly_in_octaves() {
        let octaves = |a: f32, b: f32| (swept_delay_ms(0.5, 4.0, b, 1.0) / swept_delay_ms(0.5, 4.0, a, 1.0)).log2();
        assert!((octaves(-1.0, -0.5) - octaves(0.5, 1.0)).abs() < 1e-4);
        // The linear sweep is unchanged: halfway up the LFO is halfway up the delay.
        assert_eq!(swept_delay_ms(0.5, 4.0, 0.0, 0.0), 2.5);
    }

    #[test]
    fn the_reference_tap_is_where_the_log_sweep_is_halfway() {
        for log in [0.0, 0.5, 1.0] {
            assert_eq!(reference_delay_ms(0.3, 4.0, log), swept_delay_ms(0.3, 4.0, 0.0, log));
        }
    }

    #[test]
    fn switching_the_sweep_fades_instead_of_clicking() {
        let input = sine(220.0, 0.5, 9_600);
        let block = BlockSettings { rate: Rate::Hz(0.0), ..Default::default() };
        let mut f = flanger(block);
        let s = SampleSettings { manual_ms: 0.2, depth_ms: 5.0, ..Default::default() };
        let (before, _) = run(&mut f, &s, &input[..4_800], None);
        f.set_block(&BlockSettings { sweep: Sweep::Log, ..block }, &Transport::default());
        let (after, _) = run(&mut f, &s, &input[4_800..], None);
        let out: Vec<f32> = before.into_iter().chain(after).collect();
        let largest = out[1_000..].windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
        assert!(largest < 0.1, "a step of {largest}");
    }

    #[test]
    fn mix_zero_is_bit_transparent() {
        let mut input = noise(20_000, 3);
        input[5] = -0.0;
        input[6] = 1e-40;
        input[7] = 30.0;
        for mode in MODES {
            let mut f = flanger(BlockSettings { mode, rate: Rate::Hz(3.0), stereo_phase: 0.5, invert: true, ..Default::default() });
            let s = SampleSettings { depth_ms: 4.0, feedback: 0.8, mix: 0.0, ..Default::default() };
            let (l, r) = run(&mut f, &s, &input, None);
            for i in 0..input.len() {
                assert_eq!(l[i].to_bits(), input[i].to_bits(), "{mode:?} {i}");
                assert_eq!(r[i].to_bits(), input[i].to_bits(), "{mode:?} {i}");
            }
        }
    }

    #[test]
    fn depth_zero_is_a_pure_delayed_copy() {
        let input = noise(10_000, 9);
        let mut f = flanger(BlockSettings::default());
        // 2 ms at 48 kHz is 96 samples.
        let s = SampleSettings { manual_ms: 2.0, ..Default::default() };
        let (l, r) = run(&mut f, &s, &input, None);
        for i in 0..input.len() {
            let expected = if i >= 96 { input[i - 96] } else { 0.0 };
            assert_eq!(l[i], expected, "{i}");
            assert_eq!(r[i], expected, "{i}");
        }
    }

    #[test]
    fn the_lfo_sweeps_the_delay_from_the_manual_up_by_the_depth() {
        let mut f = flanger(BlockSettings { rate: Rate::Hz(4.0), ..Default::default() });
        let s = SampleSettings { manual_ms: 0.5, depth_ms: 4.0, ..Default::default() };
        let (mut lo, mut hi) = (f32::MAX, f32::MIN);
        for _ in 0..12_000 {
            let frame = f.process(&s, &[0.0, 0.0], &mut [0.0; 2]);
            lo = lo.min(frame.delay_ms[0]);
            hi = hi.max(frame.delay_ms[0]);
            assert_eq!(frame.reference_ms, 2.5);
        }
        assert!((lo - 0.5).abs() < 1e-3 && (hi - 4.5).abs() < 1e-3, "{lo} {hi}");
        assert!(swept_delay_ms(MAX_MANUAL_MS, MAX_DEPTH_MS, 1.0, 0.0) <= longest_delay_ms());
    }

    #[test]
    fn stereo_phase_offsets_the_right_channel() {
        let mut f = flanger(BlockSettings { shape: Shape::Sine, stereo_phase: 0.5, ..Default::default() });
        let s = SampleSettings { manual_ms: 1.0, depth_ms: 4.0, ..Default::default() };
        for _ in 0..5_000 {
            let frame = f.process(&s, &[0.0, 0.0], &mut [0.0; 2]);
            // Half a cycle apart, the right is as far above the middle as the left is below.
            assert!(((frame.delay_ms[0] - 3.0) + (frame.delay_ms[1] - 3.0)).abs() < 1e-3);
            assert!(((frame.phase[1] - frame.phase[0]).rem_euclid(1.0) - 0.5).abs() < 1e-4);
        }
    }

    #[test]
    fn the_comb_notches_where_the_response_says() {
        // 1 ms against the dry signal at 50% notches 500 Hz and passes 1 kHz.
        let s = SampleSettings { manual_ms: 1.0, mix: 0.5, ..Default::default() };
        for (freq, expected) in [(500.0, 0.0), (1_000.0, 1.0)] {
            let mut f = flanger(BlockSettings::default());
            let (l, _) = run(&mut f, &s, &sine(freq, 0.5, 9_600), None);
            let gain = rms(&l[4_800..]) / (0.5 / std::f32::consts::SQRT_2);
            assert!((gain - expected).abs() < 0.01, "{freq}: {gain}");
            assert!((magnitude(freq, SR, 1.0, None, false, 0.0, 0.5) - expected).abs() < 1e-3);
        }
        // With feedback, through zero and inverted, the measured gain matches the response.
        for (mode, invert, feedback, freq) in [
            (Mode::Flange, false, 0.6, 700.0),
            (Mode::Flange, true, -0.5, 1_300.0),
            (Mode::ThroughZero, false, 0.5, 900.0),
            (Mode::ThroughZero, true, -0.7, 450.0),
        ] {
            let mut f = flanger(BlockSettings { mode, invert, ..Default::default() });
            let s = SampleSettings { manual_ms: 1.3, depth_ms: 0.0, feedback, mix: 0.7, ..Default::default() };
            // Quiet, so the soft clip stays linear.
            let (l, _) = run(&mut f, &s, &sine(freq, 0.05, 24_000), None);
            let measured = rms(&l[12_000..]) / (0.05 / std::f32::consts::SQRT_2);
            let reference = (mode == Mode::ThroughZero).then_some(1.3);
            let predicted = magnitude(freq, SR, 1.3, reference, invert, feedback, 0.7);
            assert!((measured / predicted - 1.0).abs() < 0.01, "{mode:?} {invert} {feedback}: {measured} vs {predicted}");
        }
    }

    #[test]
    fn through_zero_crosses_the_reference_tap() {
        let mut f = flanger(BlockSettings { mode: Mode::ThroughZero, rate: Rate::Hz(2.0), ..Default::default() });
        let s = SampleSettings { manual_ms: 0.5, depth_ms: 3.0, ..Default::default() };
        let (mut lo, mut hi) = (f32::MAX, f32::MIN);
        for _ in 0..24_000 {
            let frame = f.process(&s, &[0.0, 0.0], &mut [0.0; 2]);
            let relative = frame.delay_ms[0] - frame.reference_ms;
            lo = lo.min(relative);
            hi = hi.max(relative);
        }
        assert!((lo + 1.5).abs() < 1e-3 && (hi - 1.5).abs() < 1e-3, "{lo} {hi}");
    }

    #[test]
    fn inverted_through_zero_nulls_at_the_zero_point() {
        // With no depth the swept tap sits on the reference: inverted, they cancel.
        let input = noise(5_000, 7);
        let mut f = flanger(BlockSettings { mode: Mode::ThroughZero, invert: true, ..Default::default() });
        let s = SampleSettings { manual_ms: 2.0, depth_ms: 0.0, feedback: 0.5, ..Default::default() };
        let (l, _) = run(&mut f, &s, &input, None);
        assert!(l.iter().all(|y| y.abs() < 1e-6));
        // Not inverted, it's the same delayed copy as Flange mode.
        let mut f = flanger(BlockSettings { mode: Mode::ThroughZero, ..Default::default() });
        let s = SampleSettings { manual_ms: 2.0, ..Default::default() };
        let (l, _) = run(&mut f, &s, &input, None);
        for i in 96..input.len() {
            assert!((l[i] - input[i - 96]).abs() < 1e-6);
        }
    }

    #[test]
    fn no_nans_or_denormals_at_extreme_settings() {
        for mode in MODES {
            for &(manual_ms, depth_ms, feedback) in &[
                (MIN_DELAY_MS, MAX_DEPTH_MS, MAX_FEEDBACK),
                (MAX_MANUAL_MS, MAX_DEPTH_MS, -MAX_FEEDBACK),
                (MIN_DELAY_MS, 0.0, MAX_FEEDBACK),
                (f32::NAN, f32::INFINITY, f32::NAN),
            ] {
                let mut f = flanger(BlockSettings { mode, rate: Rate::Hz(10.0), stereo_phase: 0.5, ..Default::default() });
                let s = SampleSettings { manual_ms, depth_ms, feedback, mix: 1.0, output_gain: 1.0 };
                let mut input = noise(24_000, 5);
                input[100] = f32::NAN;
                input[200] = f32::INFINITY;
                input[300] = 1e30;
                input.extend(std::iter::repeat_n(0.0, SR as usize * 5));
                let (l, r) = run(&mut f, &s, &input, None);
                for y in l.iter().chain(&r) {
                    assert!(y.is_finite(), "{mode:?}");
                    assert!(*y == 0.0 || y.abs() >= f32::MIN_POSITIVE, "denormal {y:e} in {mode:?}");
                }
                // Long after the input stops, it's silent.
                assert!(l[l.len() - 1000..].iter().all(|y| y.abs() < 1e-6), "{mode:?} {s:?}");
            }
        }
    }

    #[test]
    fn stable_at_max_feedback() {
        for mode in MODES {
            for feedback in [MAX_FEEDBACK, -MAX_FEEDBACK] {
                let mut f = flanger(BlockSettings { mode, rate: Rate::Hz(0.3), stereo_phase: 0.25, ..Default::default() });
                let s = SampleSettings { manual_ms: MIN_DELAY_MS, depth_ms: 2.0, feedback, ..Default::default() };
                // A loud, sustained tone is the worst case for a feedback loop.
                let mut input = sine(60.0, 1.0, SR as usize * 3);
                input.extend(std::iter::repeat_n(0.0, SR as usize * 3));
                let (l, r) = run(&mut f, &s, &input, None);
                // The soft clip holds what's fed back below 1.
                let peak = l.iter().chain(&r).fold(0.0f32, |m, y| m.max(y.abs()));
                assert!(peak < 2.0, "{mode:?} {feedback}: {peak}");
                let tail = &l[l.len() - 4_800..];
                assert!(tail.iter().all(|y| y.abs() < 1e-4), "{mode:?} {feedback}");
            }
        }
    }

    #[test]
    fn soft_clip_is_bounded_and_linear_near_zero() {
        assert_eq!(soft_clip(0.0), 0.0);
        assert!((soft_clip(0.01) - 0.01).abs() < 1e-5);
        for i in -1000..=1000 {
            let x = i as f32 * 0.01;
            assert!(soft_clip(x).abs() <= 1.0);
            assert!(soft_clip(x + 0.01) >= soft_clip(x) - 1e-6);
        }
        assert_eq!(soft_clip(100.0), 1.0);
    }

    #[test]
    fn synced_rate_follows_the_tempo() {
        // A quarter note at 120 BPM is 2 Hz: the LFO's phase moves a quarter in 6000 samples.
        let mut f = Flanger::new(SR);
        let block = BlockSettings { rate: Rate::Sync(Division::Quarter), ..Default::default() };
        f.set_block(&block, &Transport { playing: false, tempo: Some(120.0), pos_beats: None });
        let start = f.lfo_phase();
        for _ in 0..6_000 {
            f.process(&SampleSettings::default(), &[0.0], &mut [0.0]);
        }
        assert!(((f.lfo_phase() - start).rem_euclid(1.0) - 0.25).abs() < 1e-6, "{}", f.lfo_phase());
        // Playing, it locks to the song position: beat 2.5 of a bar-long cycle is 5/8 through.
        let block = BlockSettings { rate: Rate::Sync(Division::Bar1), ..Default::default() };
        f.set_block(&block, &Transport { playing: true, tempo: Some(90.0), pos_beats: Some(6.5) });
        assert!((f.lfo_phase() - 0.625).abs() < 1e-9);
    }

    #[test]
    fn mono_works() {
        let mut f = flanger(BlockSettings { mode: Mode::ThroughZero, stereo_phase: 0.5, ..Default::default() });
        let s = SampleSettings { depth_ms: 3.0, feedback: 0.5, mix: 0.5, ..Default::default() };
        let mut out = [0.0];
        for x in noise(2_000, 4) {
            f.process(&s, &[x], &mut out);
            assert!(out[0].is_finite());
        }
    }

    #[test]
    fn switching_mode_or_polarity_fades_instead_of_clicking() {
        let s = SampleSettings { manual_ms: 3.0, depth_ms: 0.0, ..Default::default() };
        let tone = sine(50.0, 0.5, 4_800);
        // A 50 Hz tone moves at most about 0.0033 a sample; a hard switch would jump by up to 1.
        for next in [
            BlockSettings { mode: Mode::ThroughZero, invert: true, ..Default::default() },
            BlockSettings { invert: true, ..Default::default() },
        ] {
            let mut f = flanger(BlockSettings::default());
            run(&mut f, &s, &tone, None);
            f.set_block(&next, &Transport::default());
            let (l, _) = run(&mut f, &s, &tone, None);
            let biggest_step = l.windows(2).fold(0.0f32, |m, w| m.max((w[1] - w[0]).abs()));
            assert!(biggest_step < 0.01, "{next:?}: {biggest_step}");
        }
    }

    #[test]
    fn processing_never_allocates() {
        let mut f = Flanger::new(192_000.0);
        nice_assert_no_alloc::assert_no_alloc(|| {
            for i in 0..20_000 {
                if i % 512 == 0 {
                    let mode = if (i / 512) % 2 == 0 { Mode::Flange } else { Mode::ThroughZero };
                    let block = BlockSettings { mode, shape: Shape::Sine, rate: Rate::Sync(Division::Half), stereo_phase: 0.3, invert: i % 1024 == 0, sweep: if i % 4096 < 2048 { Sweep::Log } else { Sweep::Linear } };
                    f.set_block(&block, &Transport { playing: true, tempo: Some(128.0), pos_beats: Some(i as f64 / 1000.0) });
                }
                let s = SampleSettings { manual_ms: 0.4, depth_ms: 4.0, feedback: 0.7, mix: 0.5, output_gain: 1.0 };
                let x = (i as f32 * 0.01).sin();
                f.process(&s, &[x, x], &mut [0.0; 2]);
            }
        });
    }
}
