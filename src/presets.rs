//! The factory presets (ADR 0011).
//!
//! A preset is a list of parameter values by ID, in plain units (switches 0 or 1, choices by
//! their index). Any parameter a preset leaves out goes back to its default, so applying a
//! preset always lands on the same sound. The editor applies them through the host like any
//! other knob move, so they're undoable and automatable, and it shows a preset's name for as
//! long as every parameter still matches it.

use nice_plug::context::gui::GuiContext;
use nice_plug::prelude::*;

pub struct Preset {
    pub name: &'static str,
    pub description: &'static str,
    pub values: &'static [(&'static str, f32)],
}

// Choice indices: mode 0 Flange, 1 Through-zero; shape 0 Triangle, 1 Sine; division 1 is
// 4 bars, 3 is 1 bar and 8 is 1/4 (see `DivisionParam`).
pub const PRESETS: [Preset; 11] = [
    Preset {
        name: "Gentle Sweep",
        description: "A slow, even sweep with a little feedback: the classic flanger, kept polite",
        values: &[
            ("mode", 0.0), ("shape", 0.0), ("sync", 0.0), ("rate", 0.2),
            ("depth", 2.5), ("manual", 0.6), ("stereo_phase", 90.0),
            ("feedback", 0.3), ("invert", 0.0), ("mix", 0.5),
        ],
    },
    Preset {
        name: "Jet Plane",
        description: "A long, deep sweep with heavy feedback for the roaring whoosh",
        values: &[
            ("mode", 0.0), ("shape", 0.0), ("sync", 0.0), ("rate", 0.08),
            ("depth", 4.5), ("manual", 0.3), ("stereo_phase", 90.0),
            ("feedback", 0.8), ("invert", 0.0), ("mix", 0.5),
        ],
    },
    Preset {
        name: "Hollow Tube",
        description: "Negative feedback for a hollow, nasal sweep",
        values: &[
            ("mode", 0.0), ("shape", 1.0), ("sync", 0.0), ("rate", 0.15),
            ("depth", 3.0), ("manual", 1.0), ("stereo_phase", 90.0),
            ("feedback", -0.7), ("invert", 0.0), ("mix", 0.5),
        ],
    },
    Preset {
        name: "Wide Swirl",
        description: "The two channels swept in opposite directions for a wide, swirling stereo image",
        values: &[
            ("mode", 0.0), ("shape", 1.0), ("sync", 0.0), ("rate", 0.3),
            ("depth", 2.0), ("manual", 0.8), ("stereo_phase", 180.0),
            ("feedback", 0.4), ("invert", 0.0), ("mix", 0.5),
        ],
    },
    Preset {
        name: "Metal Comb",
        description: "A barely moving comb with strong feedback: a resonant, metallic ring",
        values: &[
            ("mode", 0.0), ("shape", 1.0), ("sync", 0.0), ("rate", 0.05),
            ("depth", 0.3), ("manual", 2.0), ("stereo_phase", 30.0),
            ("feedback", 0.85), ("invert", 0.0), ("mix", 0.5),
        ],
    },
    Preset {
        name: "Quick Shimmer",
        description: "A fast, shallow sweep that shimmers, close to a vibrato-tinged chorus",
        values: &[
            ("mode", 0.0), ("shape", 1.0), ("sync", 0.0), ("rate", 4.0),
            ("depth", 0.8), ("manual", 0.4), ("stereo_phase", 90.0),
            ("feedback", 0.2), ("invert", 0.0), ("mix", 0.5),
        ],
    },
    Preset {
        name: "Tape Pass",
        description: "Through-zero at full mix: two tape machines drifting past each other",
        values: &[
            ("mode", 1.0), ("shape", 1.0), ("sync", 0.0), ("rate", 0.12),
            ("depth", 3.0), ("manual", 0.5), ("stereo_phase", 0.0),
            ("feedback", 0.0), ("invert", 0.0), ("mix", 1.0),
        ],
    },
    Preset {
        name: "Vanishing Point",
        description: "Through-zero with Invert, so the sound cancels for a moment at the zero point",
        values: &[
            ("mode", 1.0), ("shape", 0.0), ("sync", 0.0), ("rate", 0.1),
            ("depth", 4.0), ("manual", 0.5), ("stereo_phase", 20.0),
            ("feedback", 0.2), ("invert", 1.0), ("mix", 1.0),
        ],
    },
    Preset {
        name: "One-Bar Sweep",
        description: "Synced: one full sweep up and down every bar, with plenty of feedback",
        values: &[
            ("mode", 0.0), ("shape", 0.0), ("sync", 1.0), ("division", 3.0),
            ("depth", 3.5), ("manual", 0.4), ("stereo_phase", 90.0),
            ("feedback", 0.6), ("invert", 0.0), ("mix", 0.5),
        ],
    },
    Preset {
        name: "Quarter Throb",
        description: "Synced: a pulsing sweep on every beat, the channels in opposition",
        values: &[
            ("mode", 0.0), ("shape", 1.0), ("sync", 1.0), ("division", 8.0),
            ("depth", 1.5), ("manual", 0.5), ("stereo_phase", 180.0),
            ("feedback", 0.5), ("invert", 0.0), ("mix", 0.5),
        ],
    },
    Preset {
        name: "Four-Bar Pass",
        description: "Synced through-zero: a slow tape pass across four bars, locked to the song",
        values: &[
            ("mode", 1.0), ("shape", 0.0), ("sync", 1.0), ("division", 1.0),
            ("depth", 4.0), ("manual", 0.5), ("stereo_phase", 45.0),
            ("feedback", 0.3), ("invert", 0.0), ("mix", 1.0),
        ],
    },
];

/// The parameters a preset doesn't set itself: the output level, which stays where the user
/// put it. The mix isn't kept, since it's part of a flanger's sound: through-zero needs 100%.
pub const KEPT: [&str; 1] = ["output"];

impl Preset {
    /// The normalized value this preset gives the parameter, or `None` for one it keeps.
    ///
    /// # Safety
    ///
    /// `param` must point into parameters that are still alive.
    pub unsafe fn target(&self, id: &str, param: ParamPtr) -> Option<f32> {
        if KEPT.contains(&id) {
            return None;
        }
        unsafe {
            Some(match self.values.iter().find(|(i, _)| *i == id) {
                Some(&(_, plain)) => param.preview_normalized(plain),
                None => param.default_normalized_value(),
            })
        }
    }

    /// Whether every parameter matches this preset.
    pub fn matches(&self, params: &dyn Params) -> bool {
        params.param_map().into_iter().all(|(id, ptr, _)| unsafe {
            self.target(&id, ptr).is_none_or(|t| (ptr.unmodulated_normalized_value() - t).abs() < 1e-4)
        })
    }

    /// Sets every parameter through the host, as one gesture per parameter.
    pub fn apply(&self, params: &dyn Params, gui: &GuiContext) {
        for (id, ptr, _) in params.param_map() {
            unsafe {
                if let Some(t) = self.target(&id, ptr) {
                    gui.raw_begin_set_parameter(ptr);
                    gui.raw_set_parameter_normalized(ptr, t);
                    gui.raw_end_set_parameter(ptr);
                }
            }
        }
    }
}

/// The preset the parameters match, if any.
pub fn current(params: &dyn Params) -> Option<&'static Preset> {
    PRESETS.iter().find(|p| p.matches(params))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{DivisionParam, FlangerParams, ModeParam, ShapeParam};

    fn set_plain<P: Param>(param: &P, value: P::Plain) {
        // SAFETY: the parameter outlives the call, and nothing else reads it meanwhile.
        unsafe { param.as_ptr()._internal_set_normalized_value(param.preview_normalized(value)) };
    }

    /// What the editor's `apply` does, without a host.
    fn load(preset: &Preset, params: &FlangerParams) {
        for (id, ptr, _) in params.param_map() {
            unsafe {
                if let Some(t) = preset.target(&id, ptr) {
                    ptr._internal_set_normalized_value(t);
                }
            }
        }
    }

    #[test]
    fn presets_name_real_parameters_in_range() {
        let params = FlangerParams::default();
        let map = params.param_map();
        let mut names: Vec<_> = PRESETS.iter().map(|p| p.name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), PRESETS.len(), "preset names must be unique");
        for preset in &PRESETS {
            for &(id, plain) in preset.values {
                assert!(!KEPT.contains(&id), "{}: sets the kept {id}", preset.name);
                let (_, ptr, _) = map.iter().find(|(i, _, _)| i == id).unwrap_or_else(|| panic!("{}: no parameter {id}", preset.name));
                let back = unsafe { ptr.preview_plain(ptr.preview_normalized(plain)) };
                assert!((back - plain).abs() <= plain.abs() * 1e-3 + 1e-3, "{}: {id} = {plain} comes back as {back}", preset.name);
            }
        }
    }

    #[test]
    fn applying_a_preset_sets_its_parameters() {
        let params = FlangerParams::default();
        set_plain(&params.output, -6.0);
        set_plain(&params.rate, 7.0);

        let one_bar = PRESETS.iter().find(|p| p.name == "One-Bar Sweep").unwrap();
        load(one_bar, &params);
        assert!(params.sync.value());
        assert_eq!(params.division.value(), DivisionParam::Bar1);
        assert_eq!(params.shape.value(), ShapeParam::Triangle);
        assert!((params.depth.value() - 3.5).abs() < 1e-3);
        assert!((params.feedback.value() - 0.6).abs() < 1e-4);
        // What the preset leaves out goes back to its default, and the output is kept.
        assert!((params.rate.value() - FlangerParams::default().rate.value()).abs() < 1e-5);
        assert_eq!(params.output.value(), -6.0);

        let vanishing = PRESETS.iter().find(|p| p.name == "Vanishing Point").unwrap();
        load(vanishing, &params);
        assert_eq!(params.mode.value(), ModeParam::ThroughZero);
        assert!(params.invert.value());
        assert!(!params.sync.value());
        assert_eq!(params.division.value(), DivisionParam::Bars2);
        assert_eq!(params.mix.value(), 1.0);
        assert_eq!(params.output.value(), -6.0);
    }

    #[test]
    fn an_applied_preset_is_recognised_until_a_knob_moves() {
        let params = FlangerParams::default();
        assert!(current(&params).is_none());
        for preset in &PRESETS {
            load(preset, &params);
            assert_eq!(current(&params).map(|p| p.name), Some(preset.name));
            // The output level doesn't count.
            set_plain(&params.output, -3.0);
            assert_eq!(current(&params).map(|p| p.name), Some(preset.name));
        }
        set_plain(&params.feedback, -0.2);
        assert!(current(&params).is_none());
    }
}
