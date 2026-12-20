use nice_plug::prelude::*;
use nice_plug_egui::EguiEditorState;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, RwLock};

mod accessibility;
pub mod delay;
mod editor;
pub mod flanger;
#[cfg(test)]
mod host_tests;
pub mod lfo;
pub mod presets;
pub mod update_check;
pub mod user_presets;

use flanger::{BlockSettings, Flanger, Mode, SampleSettings, Sweep, MAX_CHANNELS, MAX_DEPTH_MS, MAX_FEEDBACK, MAX_MANUAL_MS, MIN_DELAY_MS};
use lfo::{Division, Rate, Shape};

/// The meters' floor, in dB.
pub const FLOOR_DB: f32 = -120.0;

pub fn gain_to_db(gain: f32) -> f32 {
    if gain > 0.0 {
        (20.0 * gain.log10()).max(FLOOR_DB)
    } else {
        FLOOR_DB
    }
}

/// What the audio thread hands to the editor.
pub struct Shared {
    /// The peak of each input and output channel since the editor last read it, in dB. The
    /// editor swaps them back to the floor, so peaks between frames aren't lost.
    pub input_peak: [AtomicF32; MAX_CHANNELS],
    pub output_peak: [AtomicF32; MAX_CHANNELS],
    /// The swept tap's delay on each channel at the end of the last block, in ms.
    pub delay_ms: [AtomicF32; MAX_CHANNELS],
    /// The LFO's phase on each channel at the end of the last block, 0 to 1.
    pub phase: [AtomicF32; MAX_CHANNELS],
    pub sample_rate: AtomicF32,
    pub channels: AtomicUsize,
    /// The host's tempo, or 0 when it gives none.
    pub tempo: AtomicF32,
    pub playing: AtomicBool,
}

impl Default for Shared {
    fn default() -> Self {
        Self {
            input_peak: std::array::from_fn(|_| AtomicF32::new(FLOOR_DB)),
            output_peak: std::array::from_fn(|_| AtomicF32::new(FLOOR_DB)),
            delay_ms: std::array::from_fn(|_| AtomicF32::new(1.0)),
            phase: std::array::from_fn(|_| AtomicF32::new(0.0)),
            sample_rate: AtomicF32::new(48_000.0),
            channels: AtomicUsize::new(2),
            tempo: AtomicF32::new(0.0),
            playing: AtomicBool::new(false),
        }
    }
}

fn store_max(atomic: &AtomicF32, value: f32) {
    if value > atomic.load(Ordering::Relaxed) {
        atomic.store(value, Ordering::Relaxed);
    }
}

#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModeParam {
    #[id = "flange"]
    #[name = "Flange"]
    Flange,
    #[id = "through_zero"]
    #[name = "Through-zero"]
    ThroughZero,
}

impl ModeParam {
    pub fn mode(self) -> Mode {
        match self {
            Self::Flange => Mode::Flange,
            Self::ThroughZero => Mode::ThroughZero,
        }
    }
}

#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShapeParam {
    #[id = "triangle"]
    #[name = "Triangle"]
    Triangle,
    #[id = "sine"]
    #[name = "Sine"]
    Sine,
}

impl ShapeParam {
    pub fn shape(self) -> Shape {
        match self {
            Self::Triangle => Shape::Triangle,
            Self::Sine => Shape::Sine,
        }
    }
}

#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum SweepParam {
    #[id = "linear"]
    #[name = "Linear"]
    Linear,
    #[id = "log"]
    #[name = "Log"]
    Log,
}

impl SweepParam {
    pub fn sweep(self) -> Sweep {
        match self {
            Self::Linear => Sweep::Linear,
            Self::Log => Sweep::Log,
        }
    }
}

#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum DivisionParam {
    #[id = "8bar"]
    #[name = "8 bars"]
    Bars8,
    #[id = "4bar"]
    #[name = "4 bars"]
    Bars4,
    #[id = "2bar"]
    #[name = "2 bars"]
    Bars2,
    #[id = "1bar"]
    #[name = "1 bar"]
    Bar1,
    #[id = "2d"]
    #[name = "1/2 dotted"]
    HalfDotted,
    #[id = "2"]
    #[name = "1/2"]
    Half,
    #[id = "2t"]
    #[name = "1/2 triplet"]
    HalfTriplet,
    #[id = "4d"]
    #[name = "1/4 dotted"]
    QuarterDotted,
    #[id = "4"]
    #[name = "1/4"]
    Quarter,
    #[id = "4t"]
    #[name = "1/4 triplet"]
    QuarterTriplet,
    #[id = "8d"]
    #[name = "1/8 dotted"]
    EighthDotted,
    #[id = "8"]
    #[name = "1/8"]
    Eighth,
    #[id = "8t"]
    #[name = "1/8 triplet"]
    EighthTriplet,
    #[id = "16d"]
    #[name = "1/16 dotted"]
    SixteenthDotted,
    #[id = "16"]
    #[name = "1/16"]
    Sixteenth,
    #[id = "16t"]
    #[name = "1/16 triplet"]
    SixteenthTriplet,
    #[id = "32d"]
    #[name = "1/32 dotted"]
    ThirtySecondDotted,
    #[id = "32"]
    #[name = "1/32"]
    ThirtySecond,
    #[id = "32t"]
    #[name = "1/32 triplet"]
    ThirtySecondTriplet,
}

impl DivisionParam {
    pub fn division(self) -> Division {
        use DivisionParam as D;
        match self {
            D::Bars8 => Division::Bars8,
            D::Bars4 => Division::Bars4,
            D::Bars2 => Division::Bars2,
            D::Bar1 => Division::Bar1,
            D::HalfDotted => Division::HalfDotted,
            D::Half => Division::Half,
            D::HalfTriplet => Division::HalfTriplet,
            D::QuarterDotted => Division::QuarterDotted,
            D::Quarter => Division::Quarter,
            D::QuarterTriplet => Division::QuarterTriplet,
            D::EighthDotted => Division::EighthDotted,
            D::Eighth => Division::Eighth,
            D::EighthTriplet => Division::EighthTriplet,
            D::SixteenthDotted => Division::SixteenthDotted,
            D::Sixteenth => Division::Sixteenth,
            D::SixteenthTriplet => Division::SixteenthTriplet,
            D::ThirtySecondDotted => Division::ThirtySecondDotted,
            D::ThirtySecond => Division::ThirtySecond,
            D::ThirtySecondTriplet => Division::ThirtySecondTriplet,
        }
    }
}

#[derive(Params)]
pub struct FlangerParams {
    #[id = "mode"]
    pub mode: EnumParam<ModeParam>,
    #[id = "shape"]
    pub shape: EnumParam<ShapeParam>,
    /// How the LFO's value maps to delay (ADR 0017). Linear is what sessions saved before it have.
    #[id = "sweep"]
    pub sweep: EnumParam<SweepParam>,
    /// Lock the LFO's rate to the host's tempo instead of Hz.
    #[id = "sync"]
    pub sync: BoolParam,
    #[id = "rate"]
    pub rate: FloatParam,
    #[id = "division"]
    pub division: EnumParam<DivisionParam>,
    /// How far the LFO sweeps the delay up from the manual delay, in ms.
    #[id = "depth"]
    pub depth: FloatParam,
    /// The bottom of the sweep, in ms.
    #[id = "manual"]
    pub manual: FloatParam,
    /// How far ahead the right channel's LFO runs, in degrees.
    #[id = "stereo_phase"]
    pub stereo_phase: FloatParam,
    #[id = "feedback"]
    pub feedback: FloatParam,
    /// Flip the swept tap's polarity in the wet signal.
    #[id = "invert"]
    pub invert: BoolParam,
    #[id = "mix"]
    pub mix: FloatParam,
    #[id = "output"]
    pub output: FloatParam,
    /// Which view the editor shows. Not a parameter: hosts don't automate it, and it's saved
    /// with the session (ADR 0012).
    #[persist = "advanced_view"]
    pub advanced_view: Arc<AtomicBool>,
    /// The user preset the menu last loaded or saved, by name (ADR 0013). Not a parameter.
    #[persist = "user-preset"]
    pub user_preset: Arc<RwLock<String>>,
}

fn ms_to_string(v: f32) -> String {
    if v < 1.0 {
        format!("{v:.3}")
    } else {
        format!("{v:.2}")
    }
}

fn percent(name: &str, default: f32, min: f32, max: f32) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Linear { min, max })
        .with_smoother(SmoothingStyle::Linear(30.0))
        .with_unit("%")
        .with_value_to_string(formatters::v2s_f32_percentage(0))
        .with_string_to_value(formatters::s2v_f32_percentage())
}

impl Default for FlangerParams {
    fn default() -> Self {
        Self {
            mode: EnumParam::new("Mode", ModeParam::Flange),
            shape: EnumParam::new("Shape", ShapeParam::Triangle),
            sweep: EnumParam::new("Sweep", SweepParam::Linear),
            sync: BoolParam::new("Sync", false),
            rate: FloatParam::new("Rate", 0.25, FloatRange::Skewed { min: 0.02, max: 10.0, factor: FloatRange::skew_factor(-2.0) })
                .with_unit(" Hz")
                .with_value_to_string(Arc::new(|v| if v < 1.0 { format!("{v:.3}") } else { format!("{v:.2}") })),
            division: EnumParam::new("Sync rate", DivisionParam::Bars2),
            depth: FloatParam::new("Depth", 3.0, FloatRange::Skewed { min: 0.0, max: MAX_DEPTH_MS, factor: FloatRange::skew_factor(-1.0) })
                .with_smoother(SmoothingStyle::Linear(50.0))
                .with_unit(" ms")
                .with_value_to_string(Arc::new(ms_to_string)),
            manual: FloatParam::new(
                "Manual",
                0.5,
                FloatRange::Skewed { min: MIN_DELAY_MS, max: MAX_MANUAL_MS, factor: FloatRange::skew_factor(-1.5) },
            )
            .with_smoother(SmoothingStyle::Linear(80.0))
            .with_unit(" ms")
            .with_value_to_string(Arc::new(ms_to_string)),
            stereo_phase: FloatParam::new("Stereo phase", 90.0, FloatRange::Linear { min: 0.0, max: 180.0 })
                .with_step_size(1.0)
                .with_unit("°"),
            feedback: percent("Feedback", 0.5, -MAX_FEEDBACK, MAX_FEEDBACK),
            invert: BoolParam::new("Invert", false),
            mix: percent("Mix", 0.5, 0.0, 1.0),
            output: FloatParam::new("Output", 0.0, FloatRange::Linear { min: -24.0, max: 12.0 })
                .with_smoother(SmoothingStyle::Linear(30.0))
                .with_step_size(0.1)
                .with_unit(" dB"),
            advanced_view: Arc::new(AtomicBool::new(false)),
            user_preset: Arc::new(RwLock::new(String::new())),
        }
    }
}

impl FlangerParams {
    /// The names of the controls only the advanced view shows that are away from their
    /// defaults, so the simple view can say that something it hides is shaping the sound.
    pub fn hidden_changes(&self) -> Vec<&'static str> {
        fn changed<P: Param>(param: &P) -> bool {
            param.unmodulated_normalized_value() != param.default_normalized_value()
        }
        [
            ("Shape", changed(&self.shape)),
            ("Sweep", changed(&self.sweep)),
            ("Manual", changed(&self.manual)),
            ("Stereo phase", changed(&self.stereo_phase)),
            ("Invert", changed(&self.invert)),
        ]
        .into_iter()
        .filter_map(|(name, changed)| changed.then_some(name))
        .collect()
    }

    pub fn lfo_rate(&self) -> Rate {
        if self.sync.value() {
            Rate::Sync(self.division.value().division())
        } else {
            Rate::Hz(self.rate.value())
        }
    }

    pub fn block_settings(&self) -> BlockSettings {
        BlockSettings {
            mode: self.mode.value().mode(),
            shape: self.shape.value().shape(),
            sweep: self.sweep.value().sweep(),
            rate: self.lfo_rate(),
            stereo_phase: self.stereo_phase.value() / 360.0,
            invert: self.invert.value(),
        }
    }

    /// The smoothed settings for the next sample, advancing every smoother by one.
    fn next_sample_settings(&self) -> SampleSettings {
        SampleSettings {
            manual_ms: self.manual.smoothed.next(),
            depth_ms: self.depth.smoothed.next(),
            feedback: self.feedback.smoothed.next(),
            mix: self.mix.smoothed.next(),
            output_gain: util::db_to_gain(self.output.smoothed.next()),
        }
    }
}

pub struct OpenFlanger {
    params: Arc<FlangerParams>,
    editor_state: Arc<EguiEditorState>,
    shared: Arc<Shared>,
    /// Created in `activate()`, once the sample rate is known.
    engine: Option<Flanger>,
}

impl Default for OpenFlanger {
    fn default() -> Self {
        Self {
            params: Arc::new(FlangerParams::default()),
            editor_state: editor::default_state(),
            shared: Arc::new(Shared::default()),
            engine: None,
        }
    }
}

const fn layout(channels: u32) -> AudioIOLayout {
    AudioIOLayout {
        main_input_channels: NonZeroU32::new(channels),
        main_output_channels: NonZeroU32::new(channels),
        names: PortNames { layout: None, main_input: Some("Input"), main_output: Some("Output"), aux_inputs: &[], aux_outputs: &[] },
        ..AudioIOLayout::const_default()
    }
}

impl Plugin for OpenFlanger {
    const NAME: &'static str = "Open Flanger";
    const VENDOR: &'static str = "hamelatoire";
    const URL: &'static str = "";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[layout(2), layout(1)];

    const SAMPLE_ACCURATE_AUTOMATION: bool = false;

    type Editor = editor::Editor;
    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Self::Editor> {
        editor::create(self.editor_state.clone(), self.params.clone(), self.shared.clone())
    }

    fn activate(
        &mut self,
        audio_io_layout: &AudioIOLayout,
        buffer_config: &BufferConfig,
        context: &mut impl ActivateContext<Self>,
    ) -> bool {
        // The dry signal is never delayed, so there's no latency to report (ADRs 0004 and 0006).
        context.set_latency_samples(0);
        self.engine = Some(Flanger::new(buffer_config.sample_rate));
        self.shared.sample_rate.store(buffer_config.sample_rate, Ordering::Relaxed);
        let channels = audio_io_layout.main_output_channels.map_or(2, |c| c.get() as usize);
        self.shared.channels.store(channels.min(MAX_CHANNELS), Ordering::Relaxed);
        true
    }

    fn reset(&mut self) {
        if let Some(engine) = self.engine.as_mut() {
            engine.reset();
        }
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let Some(engine) = self.engine.as_mut() else {
            return ProcessStatus::Normal;
        };
        let params = &*self.params;
        let shared = &*self.shared;

        let transport = context.transport();
        let host = lfo::Transport { playing: transport.playing, tempo: transport.tempo, pos_beats: transport.pos_beats() };
        shared.tempo.store(host.tempo.unwrap_or(0.0) as f32, Ordering::Relaxed);
        shared.playing.store(host.playing, Ordering::Relaxed);
        engine.set_block(&params.block_settings(), &host);

        let mut input = [0.0; MAX_CHANNELS];
        let mut output = [0.0; MAX_CHANNELS];
        let mut in_peak = [0.0f32; MAX_CHANNELS];
        let mut out_peak = [0.0f32; MAX_CHANNELS];
        let mut frame = None;
        for mut samples in buffer.iter_samples() {
            let settings = params.next_sample_settings();
            let channels = samples.len().min(MAX_CHANNELS);
            for c in 0..channels {
                input[c] = samples.get_mut(c).copied().unwrap_or(0.0);
                in_peak[c] = in_peak[c].max(input[c].abs());
            }
            frame = Some(engine.process(&settings, &input[..channels], &mut output[..channels]));
            for c in 0..channels {
                if let Some(sample) = samples.get_mut(c) {
                    *sample = output[c];
                }
                out_peak[c] = out_peak[c].max(output[c].abs());
            }
        }

        for c in 0..MAX_CHANNELS {
            store_max(&shared.input_peak[c], gain_to_db(in_peak[c]));
            store_max(&shared.output_peak[c], gain_to_db(out_peak[c]));
        }
        if let Some(frame) = frame {
            for c in 0..MAX_CHANNELS {
                shared.delay_ms[c].store(frame.delay_ms[c], Ordering::Relaxed);
                shared.phase[c].store(frame.phase[c], Ordering::Relaxed);
            }
        }
        ProcessStatus::Normal
    }
}

impl ClapPlugin for OpenFlanger {
    const CLAP_ID: &'static str = "com.hamelatoire.flanger";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("A stereo flanger with tempo sync, feedback, stereo phase and a through-zero mode");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::AudioEffect,
        ClapFeature::Flanger,
        ClapFeature::Mono,
        ClapFeature::Stereo,
    ];
}

impl Vst3Plugin for OpenFlanger {
    const VST3_CLASS_ID: [u8; 16] = *b"HamelatoireFlngr";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[Vst3SubCategory::Fx, Vst3SubCategory::Modulation];
}

nice_export_clap!(OpenFlanger);
nice_export_vst3!(OpenFlanger);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_division_param_maps_to_its_division() {
        for i in 0..DivisionParam::variants().len() {
            assert!(DivisionParam::from_index(i).division().beats() > 0.0);
        }
        assert_eq!(DivisionParam::EighthTriplet.division(), Division::EighthTriplet);
    }

    #[test]
    fn defaults() {
        let params = FlangerParams::default();
        assert_eq!(params.lfo_rate(), Rate::Hz(0.25));
        let block = params.block_settings();
        assert_eq!(block.mode, Mode::Flange);
        assert_eq!(block.shape, Shape::Triangle);
        assert_eq!(block.stereo_phase, 0.25);
        assert!(!block.invert);
        assert_eq!(params.output.value(), 0.0);
    }

    /// Sets a parameter the way a host does.
    fn set_plain<P: Param>(param: &P, value: P::Plain) {
        // SAFETY: the parameter outlives the call, and nothing else reads it meanwhile.
        unsafe { param.as_ptr()._internal_set_normalized_value(param.preview_normalized(value)) };
    }

    #[test]
    fn simple_view_flags_hidden_controls_that_shape_the_sound() {
        let params = FlangerParams::default();
        assert!(params.hidden_changes().is_empty());
        set_plain(&params.manual, 2.0);
        set_plain(&params.invert, true);
        assert_eq!(params.hidden_changes(), ["Manual", "Invert"]);
        set_plain(&params.shape, ShapeParam::Sine);
        assert_eq!(params.hidden_changes(), ["Shape", "Manual", "Invert"]);
        // Controls the simple view shows don't count.
        set_plain(&params.depth, 5.0);
        set_plain(&params.feedback, 0.7);
        assert_eq!(params.hidden_changes().len(), 3);
    }

    #[test]
    fn the_view_is_saved_with_the_session() {
        let params = FlangerParams::default();
        params.advanced_view.store(true, Ordering::Relaxed);
        let saved = params.serialize_fields();
        let loaded = FlangerParams::default();
        assert!(!loaded.advanced_view.load(Ordering::Relaxed));
        loaded.deserialize_fields(&saved);
        assert!(loaded.advanced_view.load(Ordering::Relaxed));
    }

    #[test]
    fn unity_output_gain_is_exact() {
        // Mix 0 is only bit-transparent if 0 dB is exactly 1.
        assert_eq!(util::db_to_gain(0.0), 1.0);
    }

    #[test]
    fn ms_text() {
        assert_eq!(ms_to_string(0.1), "0.100");
        assert_eq!(ms_to_string(2.5), "2.50");
    }
}
