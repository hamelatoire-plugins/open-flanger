use crate::accessibility::key_step;
use crate::flanger::{magnitude, reference_delay_ms, MAX_CHANNELS};
use crate::lfo::shape_value;
use crate::presets::{current, KEPT, PRESETS};
use crate::update_check::{self, Notice, Updates};
use crate::user_presets::{Factory, PresetMenu};
use crate::{FlangerParams, ModeParam, OpenFlanger, ShapeParam, Shared, SweepParam, FLOOR_DB};
use egui::{self, Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Shape as Path, Stroke, Vec2};
use nice_plug::{context::gui::GuiContext, editor::dpi::LogicalSize, prelude::*};
use nice_plug_egui::{
    create_egui_editor, resizable_window::ResizableWindow, EguiEditor, EguiEditorState,
    EguiNiceSettings, NiceEguiApp, RepaintNotifier,
};
use std::collections::VecDeque;
use std::f32::consts::PI;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Instant;

const BACKGROUND: Color32 = Color32::from_rgb(18, 22, 28);
const PANEL: Color32 = Color32::from_rgb(27, 34, 43);
const GRAPH: Color32 = Color32::from_rgb(13, 17, 23);
const GRID: Color32 = Color32::from_rgb(44, 53, 66);
const FAINT: Color32 = Color32::from_rgb(28, 35, 45);
const LABEL: Color32 = Color32::from_rgb(130, 142, 158);
const TEXT: Color32 = Color32::from_gray(220);
const ACCENT: Color32 = Color32::from_rgb(120, 170, 255);
const RIGHT: Color32 = Color32::from_rgb(230, 140, 230);
const REFERENCE: Color32 = Color32::from_rgb(240, 190, 90);
const NEGATIVE: Color32 = Color32::from_rgb(240, 160, 70);
const LEVEL: Color32 = Color32::from_rgb(90, 200, 130);
const HOT: Color32 = Color32::from_rgb(235, 80, 70);
/// The smallest grey that passes 4.5:1 as text on every panel (ADR 0018).
const DIM: Color32 = Color32::from_gray(136);

const WINDOW_SIZE: LogicalSize<f32> = LogicalSize::new(1000.0, 660.0);
const MIN_SIZE: LogicalSize<f32> = LogicalSize::new(940.0, 620.0);

const METER_MIN: f32 = -60.0;
const METER_MAX: f32 = 6.0;
const FALL_DB_PER_SECOND: f32 = 30.0;
/// How many frames of sweep the trace keeps.
const HISTORY: usize = 300;
/// The response view's range.
const RESPONSE_MIN_DB: f32 = -36.0;
const RESPONSE_MAX_DB: f32 = 18.0;
const FREQ_MIN: f32 = 20.0;
const FREQ_MAX: f32 = 20_000.0;

pub type Editor = EguiEditor<FlangerEditor>;

pub fn default_state() -> Arc<EguiEditorState> {
    EguiEditorState::from_size(WINDOW_SIZE, 1.0)
}

pub fn create(editor_state: Arc<EguiEditorState>, params: Arc<FlangerParams>, shared: Arc<Shared>) -> Option<Editor> {
    create_egui_editor(
        editor_state,
        RepaintNotifier::new(),
        EguiNiceSettings::new().with_resize_hint(ResizeHint::resizable().with_min_logical_size(MIN_SIZE)),
        FlangerEditor {
            presets: PresetMenu::new(OpenFlanger::NAME, OpenFlanger::CLAP_ID, &KEPT, params.user_preset.clone()),
            params,
            shared,
            updates: Updates::new(),
            gui: None,
            meters: Meters::default(),
            history: VecDeque::with_capacity(HISTORY),
        },
    )
}

/// The meters as drawn: they jump up to a new peak and fall back slowly.
struct Meters {
    input: [f32; 2],
    output: [f32; 2],
    last: Option<Instant>,
}

impl Default for Meters {
    fn default() -> Self {
        Self { input: [FLOOR_DB; 2], output: [FLOOR_DB; 2], last: None }
    }
}

impl Meters {
    fn update(&mut self, shared: &Shared) {
        let now = Instant::now();
        let fall = self.last.map_or(0.0, |t| (now - t).as_secs_f32()) * FALL_DB_PER_SECOND;
        self.last = Some(now);
        for c in 0..2 {
            self.input[c] = (self.input[c] - fall).max(shared.input_peak[c].swap(FLOOR_DB, Ordering::Relaxed));
            self.output[c] = (self.output[c] - fall).max(shared.output_peak[c].swap(FLOOR_DB, Ordering::Relaxed));
        }
    }
}

/// The swept tap's delay on each channel at one editor frame, in ms.
type Snapshot = [f32; MAX_CHANNELS];

fn snapshot(shared: &Shared) -> Snapshot {
    std::array::from_fn(|c| shared.delay_ms[c].load(Ordering::Relaxed))
}

pub struct FlangerEditor {
    params: Arc<FlangerParams>,
    shared: Arc<Shared>,
    /// Only set while the window is open.
    gui: Option<GuiContext>,
    meters: Meters,
    /// The newest snapshot is at the back.
    history: VecDeque<Snapshot>,
    /// The preset menu, with the user presets (ADR 0013).
    presets: PresetMenu,
    /// The opt-in update check (ADR 0015).
    updates: Updates,
}

impl NiceEguiApp for FlangerEditor {
    fn build(
        &mut self,
        ctx: egui::Context,
        gui: GuiContext,
        _frame: &mut nice_plug_egui::Frame,
    ) -> Result<(), nice_plug_egui::baseview::HandlerError> {
        let mut style = (*ctx.global_style()).clone();
        style.visuals = egui::Visuals::dark();
        style.visuals.panel_fill = BACKGROUND;
        style.visuals.selection.bg_fill = ACCENT.gamma_multiply(0.6);
        ctx.set_global_style(style);
        self.gui = Some(gui);
        self.presets.refresh();
        // Only does anything if the user has turned the update check on (ADR 0015).
        self.updates.start();
        Ok(())
    }

    fn editor_closed(&mut self) {
        self.gui = None;
        self.history.clear();
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut nice_plug_egui::Frame) {
        let Some(gui) = self.gui.as_ref() else {
            return;
        };
        let setter = &gui.param_setter();
        let (params, shared) = (&*self.params, &*self.shared);
        self.meters.update(shared);
        if self.history.len() == HISTORY {
            self.history.pop_front();
        }
        self.history.push_back(snapshot(shared));
        let (meters, history) = (&self.meters, &self.history);
        let presets = &mut self.presets;
        let updates = &mut self.updates;
        let advanced = params.advanced_view.load(Ordering::Relaxed);
        ui.ctx().request_repaint();

        ResizableWindow::new("resize")
            .min_size(Vec2::new(MIN_SIZE.width, MIN_SIZE.height))
            .show(ui, |ui| {
                egui::Frame::default().inner_margin(10.0).show(ui, |ui| {
                    top_bar(ui, gui, setter, params, shared, presets, updates);
                    ui.add_space(6.0);

                    let full = ui.available_rect_before_wrap();
                    ui.allocate_rect(full, Sense::hover());
                    let gap = 10.0;
                    // The simple view has one row of five knobs, so the graphs get the rest.
                    let bottom_height = if advanced { 150.0 } else { 120.0 };
                    let bottom = Rect::from_min_max(Pos2::new(full.left(), full.bottom() - bottom_height), full.max);
                    let top = Rect::from_min_max(full.min, Pos2::new(full.right(), bottom.top() - gap));
                    let meters_rect = Rect::from_min_max(Pos2::new(top.right() - 120.0, top.top()), top.max);
                    let lfo_rect = Rect::from_min_max(
                        Pos2::new(meters_rect.left() - gap - 230.0, top.top()),
                        Pos2::new(meters_rect.left() - gap, top.bottom()),
                    );
                    let graphs = Rect::from_min_max(top.min, Pos2::new(lfo_rect.left() - gap, top.bottom()));
                    let split = graphs.top() + (graphs.height() - gap) * 0.55;
                    let response_rect = Rect::from_min_max(graphs.min, Pos2::new(graphs.right(), split));
                    let sweep_rect = Rect::from_min_max(Pos2::new(graphs.left(), split + gap), graphs.max);

                    response_view(ui, response_rect, params, shared, history.back());
                    sweep_view(ui, sweep_rect, params, shared, history);
                    lfo_view(ui, lfo_rect, params, shared);
                    level_meters(ui, meters_rect, meters, shared, params);
                    if advanced {
                        controls(ui, setter, bottom, params, shared, true);
                    } else {
                        let toggles_rect = Rect::from_min_max(Pos2::new(bottom.right() - 300.0, bottom.top()), bottom.max);
                        let knobs_rect = Rect::from_min_max(bottom.min, Pos2::new(toggles_rect.left() - gap, bottom.bottom()));
                        controls(ui, setter, knobs_rect, params, shared, false);
                        simple_toggles(ui, setter, toggles_rect, params);
                    }
                });
            });
    }
}

fn set<P: Param>(setter: &ParamSetter, param: &P, value: P::Plain) {
    setter.begin_set_parameter(param);
    setter.set_parameter(param, value);
    setter.end_set_parameter(param);
}

fn top_bar(
    ui: &mut egui::Ui,
    gui: &GuiContext,
    setter: &ParamSetter,
    params: &FlangerParams,
    shared: &Shared,
    presets: &mut PresetMenu,
    updates: &mut Updates,
) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("OPEN FLANGER").size(17.0).strong().color(Color32::from_gray(225)));
        ui.add_space(20.0);
        let mode = params.mode.value();
        for (m, text, hover) in [
            (ModeParam::Flange, "FLANGE", "The swept delay against the dry signal"),
            (
                ModeParam::ThroughZero,
                "THROUGH-ZERO",
                "The swept delay against a fixed reference delay in the middle of the sweep, so the delay between them passes through zero. Fullest at 100% mix; with Invert it cancels at the zero point",
            ),
        ] {
            if ui
                .add_sized([118.0, 22.0], egui::Button::selectable(mode == m, text).wrap_mode(egui::TextWrapMode::Extend))
                .on_hover_text(hover)
                .clicked()
                && mode != m
            {
                set(setter, &params.mode, m);
            }
        }
        ui.add_space(20.0);
        let advanced = params.advanced_view.load(Ordering::Relaxed);
        for (text, value, hover) in [
            ("SIMPLE", false, "The main controls only. The hidden ones keep working as set"),
            ("ADVANCED", true, "Every control: the LFO shape, manual, stereo phase and invert"),
        ] {
            if ui.add_sized([84.0, 22.0], egui::Button::selectable(advanced == value, text)).on_hover_text(hover).clicked() {
                params.advanced_view.store(value, Ordering::Relaxed);
            }
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            update_menu(ui, updates);
            let tempo = shared.tempo.load(Ordering::Relaxed);
            let playing = shared.playing.load(Ordering::Relaxed);
            let text = if tempo > 0.0 { format!("{tempo:.1} BPM") } else { "no host tempo (120 BPM)".to_owned() };
            ui.label(RichText::new(text).color(if playing { ACCENT } else { LABEL }));
        });
    });
    // The presets have a row of their own: with their buttons they don't fit beside the rest.
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new("PRESET").color(LABEL));
        let factory: Vec<Factory> = PRESETS.iter().map(|p| Factory { name: p.name, description: p.description }).collect();
        let selected = current(params).and_then(|c| PRESETS.iter().position(|p| p.name == c.name));
        if let Some(preset) = presets.ui(ui, params, gui, &factory, selected).and_then(|i| PRESETS.get(i)) {
            preset.apply(params, gui);
        }
    });
}

/// The top bar's update menu (ADR 0015): the notice when a newer release is out, and the opt-in
/// setting. The text says what is sent. Nothing is downloaded or installed.
fn update_menu(ui: &mut egui::Ui, updates: &mut Updates) {
    let notice: Option<Notice> = updates.visible();
    let label = match &notice {
        Some(_) => RichText::new("New version").color(NEGATIVE).strong(),
        None => RichText::new("Updates"),
    };
    egui::ComboBox::from_id_salt("update-menu").width(90.0).selected_text(label).show_ui(ui, |ui| {
        ui.set_max_width(280.0);
        if let Some(n) = &notice {
            ui.label(format!("{} is out.", n.tag));
            if ui.button("Open release page").clicked() {
                update_check::open_release_page(&n.url);
            }
            if ui.button("Skip this version").clicked() {
                updates.skip(&n.tag);
            }
            if ui.button("Dismiss").clicked() {
                updates.dismiss();
            }
            ui.separator();
        }
        let mut on = updates.state.enabled;
        if ui.checkbox(&mut on, "Check for updates").changed() {
            updates.set_enabled(on);
        }
        let note = "Off by default. When on, at most once a day, it asks GitHub for the latest release. Sent: your IP address and this plugin's version. Nothing is downloaded or installed.";
        ui.add(egui::Label::new(RichText::new(note).small()).wrap());
    });
}

fn freq_to_x(freq: f32, plot: Rect) -> f32 {
    plot.left() + (freq / FREQ_MIN).ln() / (FREQ_MAX / FREQ_MIN).ln() * plot.width()
}

/// The comb filter the flanger makes right now, across the spectrum: left solid, right faint.
fn response_view(ui: &mut egui::Ui, rect: Rect, params: &FlangerParams, shared: &Shared, last: Option<&Snapshot>) {
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 6.0, GRAPH);
    let plot = Rect::from_min_max(rect.min + Vec2::new(40.0, 30.0), rect.max - Vec2::new(14.0, 22.0));
    let y_of = |db: f32| plot.bottom() - ((db - RESPONSE_MIN_DB) / (RESPONSE_MAX_DB - RESPONSE_MIN_DB)).clamp(0.0, 1.0) * plot.height();
    for db in [-36.0, -24.0, -12.0, 0.0, 12.0] {
        let y = y_of(db);
        painter.line_segment([Pos2::new(plot.left(), y), Pos2::new(plot.right(), y)], Stroke::new(1.0, if db == 0.0 { GRID } else { FAINT }));
        painter.text(Pos2::new(plot.left() - 6.0, y), Align2::RIGHT_CENTER, format!("{db:.0}"), FontId::proportional(10.0), DIM);
    }
    for (freq, text) in [(50.0, "50"), (100.0, "100"), (200.0, "200"), (500.0, "500"), (1_000.0, "1k"), (2_000.0, "2k"), (5_000.0, "5k"), (10_000.0, "10k")] {
        let x = freq_to_x(freq, plot);
        painter.line_segment([Pos2::new(x, plot.top()), Pos2::new(x, plot.bottom())], Stroke::new(1.0, FAINT));
        painter.text(Pos2::new(x, plot.bottom() + 4.0), Align2::CENTER_TOP, text, FontId::proportional(10.0), DIM);
    }
    painter.text(Pos2::new(plot.left() - 6.0, plot.bottom() + 4.0), Align2::RIGHT_TOP, "dB", FontId::proportional(10.0), DIM);

    let sample_rate = shared.sample_rate.load(Ordering::Relaxed).max(1.0);
    let (manual, depth) = (params.manual.value(), params.depth.value());
    let through_zero = params.mode.value() == ModeParam::ThroughZero;
    let reference = through_zero.then(|| reference_delay_ms(manual, depth, params.sweep.value().sweep().amount()));
    let (invert, feedback, mix) = (params.invert.value(), params.feedback.value(), params.mix.value());
    let stereo = shared.channels.load(Ordering::Relaxed) > 1;
    let delays = last.copied().unwrap_or([manual; MAX_CHANNELS]);
    let top_freq = FREQ_MAX.min(sample_rate * 0.49);
    for c in (0..if stereo { 2 } else { 1 }).rev() {
        // Three points a pixel, so the dense notches at the top stay sharp.
        let steps = (plot.width() * 3.0).max(100.0) as usize;
        let points: Vec<Pos2> = (0..=steps)
            .filter_map(|i| {
                let freq = FREQ_MIN * (FREQ_MAX / FREQ_MIN).powf(i as f32 / steps as f32);
                (freq <= top_freq).then(|| {
                    let gain = magnitude(freq, sample_rate, delays[c], reference, invert, feedback, mix);
                    let db = 20.0 * gain.max(1e-6).log10();
                    Pos2::new(freq_to_x(freq, plot), y_of(db))
                })
            })
            .collect();
        let (color, width) = if c == 0 { (ACCENT, 2.0) } else { (RIGHT.gamma_multiply(0.5), 1.2) };
        if c == 0 {
            // A polygon fill would cover the notches, so fill under each point with a thin bar.
            for p in points.iter().step_by(3) {
                painter.line_segment([*p, Pos2::new(p.x, plot.bottom())], Stroke::new(1.0, ACCENT.gamma_multiply(0.06)));
            }
        }
        painter.add(Path::line(points, Stroke::new(width, color)));
    }

    painter.text(rect.left_top() + Vec2::new(12.0, 8.0), Align2::LEFT_TOP, "RESPONSE", FontId::proportional(12.0), LABEL);
    painter.text(
        rect.left_top() + Vec2::new(90.0, 8.0),
        Align2::LEFT_TOP,
        if stereo { "the comb filter now  (left solid, right faint)" } else { "the comb filter now" },
        FontId::proportional(12.0),
        DIM,
    );
    // A comb's notches are 1 / delay apart, whatever the polarity.
    let text = match reference {
        Some(r) if (delays[0] - r).abs() < 0.02 => "at the zero point".to_owned(),
        Some(r) => format!("{:+.2} ms from the zero point", delays[0] - r),
        None => format!("{:.2} ms  notches every {}", delays[0], hz_text(1000.0 / delays[0].max(1e-3))),
    };
    painter.text(rect.right_top() + Vec2::new(-12.0, 8.0), Align2::RIGHT_TOP, text, FontId::proportional(12.0), TEXT);
}

fn hz_text(v: f32) -> String {
    if v >= 1000.0 {
        format!("{:.1} kHz", v / 1000.0)
    } else {
        format!("{v:.0} Hz")
    }
}

/// The range of delays the trace shows, in ms, and its grid step.
fn scale(params: &FlangerParams) -> (f32, f32) {
    let most = params.manual.value() + params.depth.value();
    let step = if most > 5.0 { 1.0 } else if most > 2.0 { 0.5 } else if most > 1.0 { 0.25 } else { 0.1 };
    let top = ((most + step * 0.5) / step).ceil() * step;
    (top, step)
}

/// The swept delay over the last few seconds: left solid, right faint.
fn sweep_view(ui: &mut egui::Ui, rect: Rect, params: &FlangerParams, shared: &Shared, history: &VecDeque<Snapshot>) {
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 6.0, GRAPH);
    let plot = Rect::from_min_max(rect.min + Vec2::new(40.0, 30.0), rect.max - Vec2::new(14.0, 20.0));
    let (top, step) = scale(params);
    let y_of = |ms: f32| plot.bottom() - (ms / top).clamp(0.0, 1.0) * plot.height();
    let mut ms = 0.0;
    while ms <= top + 1e-3 {
        let y = y_of(ms);
        painter.line_segment([Pos2::new(plot.left(), y), Pos2::new(plot.right(), y)], Stroke::new(1.0, FAINT));
        let text = if step < 0.5 { format!("{ms:.2}") } else { format!("{ms:.1}") };
        painter.text(Pos2::new(plot.left() - 6.0, y), Align2::RIGHT_CENTER, text, FontId::proportional(10.0), DIM);
        ms += step;
    }
    painter.text(Pos2::new(plot.left() - 6.0, plot.bottom() + 4.0), Align2::RIGHT_TOP, "ms", FontId::proportional(10.0), DIM);
    painter.text(Pos2::new(plot.right(), plot.bottom() + 4.0), Align2::RIGHT_TOP, "now", FontId::proportional(10.0), DIM);

    // The sweep the knobs set, shaded.
    let (manual, depth) = (params.manual.value(), params.depth.value());
    painter.rect_filled(Rect::from_x_y_ranges(plot.x_range(), y_of(manual + depth)..=y_of(manual)), 0.0, ACCENT.gamma_multiply(0.07));
    let through_zero = params.mode.value() == ModeParam::ThroughZero;
    if through_zero {
        let y = y_of(reference_delay_ms(manual, depth, params.sweep.value().sweep().amount()));
        painter.add(Path::dashed_line(&[Pos2::new(plot.left(), y), Pos2::new(plot.right(), y)], Stroke::new(1.5, REFERENCE), 6.0, 4.0));
        painter.text(Pos2::new(plot.right() - 16.0, y - 3.0), Align2::RIGHT_BOTTOM, "reference (zero point)", FontId::proportional(10.0), REFERENCE);
    }

    let stereo = shared.channels.load(Ordering::Relaxed) > 1;
    let n = history.len();
    if n >= 2 {
        let x_of = |i: usize| plot.right() - (n - 1 - i) as f32 / (HISTORY - 1) as f32 * plot.width();
        for c in (0..if stereo { 2 } else { 1 }).rev() {
            let points: Vec<Pos2> = history.iter().enumerate().map(|(i, snap)| Pos2::new(x_of(i), y_of(snap[c]))).collect();
            let (color, width) = if c == 0 { (ACCENT, 2.0) } else { (RIGHT.gamma_multiply(0.6), 1.2) };
            painter.add(Path::line(points, Stroke::new(width, color)));
        }
        if let Some(last) = history.back() {
            painter.circle_filled(Pos2::new(plot.right(), y_of(last[0])), 4.5, ACCENT);
        }
    }

    painter.text(rect.left_top() + Vec2::new(12.0, 8.0), Align2::LEFT_TOP, "SWEEP", FontId::proportional(12.0), LABEL);
    painter.text(rect.left_top() + Vec2::new(70.0, 8.0), Align2::LEFT_TOP, "the delay over time", FontId::proportional(12.0), DIM);
    painter.text(
        rect.right_top() + Vec2::new(-12.0, 8.0),
        Align2::RIGHT_TOP,
        format!("{} to {} ms", ms_text(manual), ms_text(manual + depth)),
        FontId::proportional(12.0),
        TEXT,
    );
}

fn ms_text(v: f32) -> String {
    if v < 1.0 {
        format!("{v:.2}")
    } else {
        format!("{v:.1}")
    }
}

/// One cycle of the LFO with a dot where each channel is in it.
fn lfo_view(ui: &mut egui::Ui, rect: Rect, params: &FlangerParams, shared: &Shared) {
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 6.0, GRAPH);
    let plot = Rect::from_min_max(rect.min + Vec2::new(12.0, 34.0), rect.max - Vec2::new(12.0, 40.0));
    let shape = params.shape.value().shape();
    let y_of = |v: f32| plot.center().y - v * plot.height() * 0.5;
    painter.line_segment([Pos2::new(plot.left(), plot.center().y), Pos2::new(plot.right(), plot.center().y)], Stroke::new(1.0, GRID));
    for v in [-1.0, 1.0] {
        painter.line_segment([Pos2::new(plot.left(), y_of(v)), Pos2::new(plot.right(), y_of(v))], Stroke::new(1.0, FAINT));
    }
    painter.text(Pos2::new(plot.right(), y_of(1.0) + 3.0), Align2::RIGHT_TOP, "longest", FontId::proportional(10.0), DIM);
    painter.text(Pos2::new(plot.right(), y_of(-1.0) - 3.0), Align2::RIGHT_BOTTOM, "shortest", FontId::proportional(10.0), DIM);
    let points: Vec<Pos2> = (0..=300)
        .map(|i| {
            let p = i as f32 / 300.0;
            Pos2::new(plot.left() + p * plot.width(), y_of(shape_value(shape, p as f64)))
        })
        .collect();
    painter.add(Path::line(points, Stroke::new(2.0, LABEL.gamma_multiply(0.6))));

    let stereo = shared.channels.load(Ordering::Relaxed) > 1;
    let at = |phase: f32| Pos2::new(plot.left() + phase * plot.width(), y_of(shape_value(shape, phase as f64)));
    if stereo {
        painter.circle_stroke(at(shared.phase[1].load(Ordering::Relaxed)), 5.0, Stroke::new(1.8, RIGHT));
    }
    painter.circle_filled(at(shared.phase[0].load(Ordering::Relaxed)), 5.0, ACCENT);

    painter.text(rect.left_top() + Vec2::new(12.0, 8.0), Align2::LEFT_TOP, "LFO", FontId::proportional(12.0), LABEL);
    let rate = if params.sync.value() { params.division.to_string() } else { params.rate.to_string() };
    painter.text(rect.right_top() + Vec2::new(-12.0, 8.0), Align2::RIGHT_TOP, rate, FontId::proportional(12.0), TEXT);
    let legend = if stereo { "dot: left   ring: right" } else { "mono" };
    painter.text(Pos2::new(rect.center().x, rect.bottom() - 12.0), Align2::CENTER_BOTTOM, legend, FontId::proportional(11.0), DIM);
}

fn level_meters(ui: &mut egui::Ui, rect: Rect, meters: &Meters, shared: &Shared, params: &FlangerParams) {
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 6.0, PANEL);
    let channels = shared.channels.load(Ordering::Relaxed).clamp(1, 2);
    // The mix as a dry/wet bar along the bottom.
    let mix_bar = Rect::from_min_max(Pos2::new(rect.left() + 10.0, rect.bottom() - 18.0), Pos2::new(rect.right() - 10.0, rect.bottom() - 12.0));
    let bars = Rect::from_min_max(rect.min + Vec2::new(8.0, 30.0), Pos2::new(rect.right() - 8.0, mix_bar.top() - 44.0));
    let column = bars.width() / 2.0;
    let y_of = |db: f32| bars.bottom() - ((db - METER_MIN) / (METER_MAX - METER_MIN)).clamp(0.0, 1.0) * bars.height();
    for (index, (title, values)) in [("IN", &meters.input), ("OUT", &meters.output)].into_iter().enumerate() {
        let area = Rect::from_min_size(Pos2::new(bars.left() + column * index as f32, bars.top()), Vec2::new(column, bars.height()));
        let width = (column - 14.0) / channels as f32;
        for (c, &db) in values[..channels].iter().enumerate() {
            let left = area.left() + 5.0 + c as f32 * (width + 3.0);
            let bar = Rect::from_min_max(Pos2::new(left, area.top()), Pos2::new(left + width, area.bottom()));
            painter.rect_filled(bar, 2.0, GRAPH);
            let color = if db > 0.0 { HOT } else if db > -6.0 { Color32::from_rgb(230, 200, 80) } else { LEVEL };
            painter.rect_filled(Rect::from_min_max(Pos2::new(bar.left(), y_of(db)), bar.max), 2.0, color);
        }
        let y0 = y_of(0.0);
        painter.line_segment([Pos2::new(area.left() + 3.0, y0), Pos2::new(area.right() - 3.0, y0)], Stroke::new(1.0, LABEL));
        painter.text(Pos2::new(area.center().x, rect.top() + 10.0), Align2::CENTER_TOP, title, FontId::proportional(12.0), LABEL);
        let peak = values[..channels].iter().copied().fold(FLOOR_DB, f32::max);
        let text = if peak <= METER_MIN { "-∞".to_owned() } else { format!("{peak:.1}") };
        painter.text(Pos2::new(area.center().x, bars.bottom() + 6.0), Align2::CENTER_TOP, text, FontId::proportional(12.0), TEXT);
    }
    let mix = params.mix.value();
    painter.text(Pos2::new(mix_bar.left(), mix_bar.top() - 4.0), Align2::LEFT_BOTTOM, "DRY", FontId::proportional(10.0), LABEL);
    painter.text(Pos2::new(mix_bar.right(), mix_bar.top() - 4.0), Align2::RIGHT_BOTTOM, "WET", FontId::proportional(10.0), LABEL);
    painter.rect_filled(mix_bar, 2.0, GRAPH);
    painter.rect_filled(Rect::from_min_max(mix_bar.min, Pos2::new(mix_bar.left() + mix * mix_bar.width(), mix_bar.bottom())), 2.0, ACCENT);
}

/// Two stacked buttons in a cell, one per choice.
fn choice(ui: &mut egui::Ui, area: Rect, options: [(&str, &str, bool); 2]) -> Option<usize> {
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area));
    child.spacing_mut().item_spacing = Vec2::new(4.0, 8.0);
    // Little padding, so the longest names stay on one line at the minimum window width.
    child.spacing_mut().button_padding.x = 1.0;
    let mut clicked = None;
    for (i, (text, hover, selected)) in options.into_iter().enumerate() {
        let button = egui::Button::selectable(selected, RichText::new(text).size(12.0)).wrap_mode(egui::TextWrapMode::Extend);
        if child.add_sized([area.width(), 24.0], button).on_hover_text(hover).clicked() && !selected {
            clicked = Some(i);
        }
    }
    clicked
}

/// The simple view's switch for the rate, and a warning when a control it hides is shaping the
/// sound.
fn simple_toggles(ui: &mut egui::Ui, setter: &ParamSetter, rect: Rect, params: &FlangerParams) {
    ui.painter().rect_filled(rect, 6.0, PANEL);
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink(12.0)));
    let ui = &mut child;
    ui.spacing_mut().item_spacing = Vec2::new(4.0, 7.0);

    let sync = params.sync.value();
    ui.horizontal(|ui| {
        ui.add_sized([60.0, 22.0], egui::Label::new(RichText::new("Rate").color(TEXT)));
        for (i, (text, hover, selected)) in [
            ("Hz", "A free rate in Hz", !sync),
            ("SYNC", "Lock the rate to the host's tempo, and the LFO to the song position while it plays", sync),
        ]
        .into_iter()
        .enumerate()
        {
            if ui.add_sized([80.0, 22.0], egui::Button::selectable(selected, text)).on_hover_text(hover).clicked() && !selected {
                set(setter, &params.sync, i == 1);
            }
        }
    });
    let hidden = params.hidden_changes();
    if !hidden.is_empty() {
        let text = format!("Also set in Advanced: {}", hidden.join(", "));
        let label = egui::Label::new(RichText::new(text).size(11.0).color(NEGATIVE)).truncate().sense(Sense::click());
        if ui.add(label).on_hover_text("These controls are hidden here but still shape the sound. Click to show them").clicked() {
            params.advanced_view.store(true, Ordering::Relaxed);
        }
    }
}

/// The knobs along the bottom: the simple view's five, or the advanced view's eleven cells in three
/// sections.
fn controls(ui: &mut egui::Ui, setter: &ParamSetter, rect: Rect, params: &FlangerParams, shared: &Shared, advanced: bool) {
    let gap = 10.0;
    // The simple view has the modulation's rate and depth, the feedback and the mix and output.
    let cells = if advanced { 11.0 } else { 5.0 };
    let cell = (rect.width() - 2.0 * gap) / cells;
    let mut left = rect.left();
    let mut section = |cells: f32| {
        let r = Rect::from_min_max(Pos2::new(left, rect.top()), Pos2::new(left + cells * cell, rect.bottom()));
        left = r.right() + gap;
        r
    };
    let mod_rect = section(if advanced { 5.0 } else { 2.0 });
    let delay_rect = section(if advanced { 4.0 } else { 1.0 });
    let out_rect = section(2.0);
    // The feedback is the delay section's first knob in the simple view, its second in the advanced.
    let feedback_cell = if advanced { 1 } else { 0 };
    let knob_area = |r: Rect, i: usize| Rect::from_min_size(Pos2::new(r.left() + cell * i as f32, r.top() + 30.0), Vec2::new(cell, 84.0));
    let button_area = |r: Rect, i: usize| {
        Rect::from_min_max(
            Pos2::new(r.left() + cell * i as f32 + 6.0, r.top() + 34.0),
            Pos2::new(r.left() + cell * (i + 1) as f32 - 6.0, r.top() + 100.0),
        )
    };

    for (r, title) in [(mod_rect, "MODULATION"), (delay_rect, "DELAY"), (out_rect, "OUTPUT")] {
        ui.painter().rect_filled(r, 6.0, PANEL);
        ui.painter().text(r.left_top() + Vec2::new(12.0, 8.0), Align2::LEFT_TOP, title, FontId::proportional(12.0), LABEL);
    }
    let stereo = shared.channels.load(Ordering::Relaxed) > 1;

    let sync = params.sync.value();
    if sync {
        knob(ui, setter, &params.division, "RATE", "The LFO's cycle as a note length at the host's tempo. A bar is four beats", true, 0.0, knob_area(mod_rect, 0));
    } else {
        knob(ui, setter, &params.rate, "RATE", "The LFO's speed in cycles per second", true, 0.0, knob_area(mod_rect, 0));
    }
    knob(ui, setter, &params.depth, "DEPTH", "How far the LFO sweeps the delay up from the manual delay, in ms. 0 is a static comb", true, 0.0, knob_area(mod_rect, 1));
    if advanced {
        knob(
            ui,
            setter,
            &params.stereo_phase,
            "STEREO",
            "How far ahead the right channel's LFO runs of the left's. 180° sweeps them in opposite directions",
            stereo,
            0.0,
            knob_area(mod_rect, 2),
        );
        if let Some(i) = choice(
            ui,
            button_area(mod_rect, 3),
            [
                ("Hz", "A free rate in Hz", !sync),
                ("SYNC", "Lock the rate to the host's tempo, and the LFO to the song position while it plays", sync),
            ],
        ) {
            set(setter, &params.sync, i == 1);
        }
        let shape = params.shape.value();
        if let Some(i) = choice(
            ui,
            button_area(mod_rect, 4),
            [
                ("TRIANGLE", "A steady sweep at an even speed, the classic flanger", shape == ShapeParam::Triangle),
                ("SINE", "A smooth sweep that lingers at each end", shape == ShapeParam::Sine),
            ],
        ) {
            set(setter, &params.shape, if i == 0 { ShapeParam::Triangle } else { ShapeParam::Sine });
        }

        knob(ui, setter, &params.manual, "MANUAL", "The shortest delay, the bottom of the sweep, in ms. Shorter moves the notches up", true, 0.0, knob_area(delay_rect, 0));
    }
    let zero = params.feedback.preview_normalized(0.0);
    knob(
        ui,
        setter,
        &params.feedback,
        "FEEDBACK",
        "Feeds the wet signal back into the delay for sharper, ringing peaks. Negative flips its polarity for a hollower sound",
        true,
        zero,
        knob_area(delay_rect, feedback_cell),
    );
    if advanced {
        let invert = params.invert.value();
        if let Some(i) = choice(
            ui,
            button_area(delay_rect, 2),
            [
                ("NORMAL", "The swept delay as it is", !invert),
                ("INVERT", "Flip the swept delay's polarity: the notches move to where the peaks were, and through zero cancels at the zero point", invert),
            ],
        ) {
            set(setter, &params.invert, i == 1);
        }
        let sweep = params.sweep.value();
        if let Some(i) = choice(
            ui,
            button_area(delay_rect, 3),
            [
                ("LINEAR", "The delay sweeps evenly in milliseconds", sweep == SweepParam::Linear),
                ("LOG", "The delay sweeps evenly in octaves, so the notches move at an even pace and linger less at the long end", sweep == SweepParam::Log),
            ],
        ) {
            set(setter, &params.sweep, if i == 0 { SweepParam::Linear } else { SweepParam::Log });
        }
    }

    knob(ui, setter, &params.mix, "MIX", "The flanged sound against the dry one. 50% gives the deepest notches; 0% is the dry signal untouched", true, 0.0, knob_area(out_rect, 0));
    let zero = params.output.preview_normalized(0.0);
    knob(ui, setter, &params.output, "OUTPUT", "The level after the mix", true, zero, knob_area(out_rect, 1));
}

/// A knob with its name and value under it. Drag up and down to turn it (hold Shift for fine
/// steps), double-click to reset it. The arc fills from `origin`, a normalized value.
#[allow(clippy::too_many_arguments)]
fn knob<P: Param>(ui: &mut egui::Ui, setter: &ParamSetter, param: &P, label: &str, hover: &str, enabled: bool, origin: f32, area: Rect) {
    let size = 44.0;
    let knob_rect = Rect::from_center_size(Pos2::new(area.center().x, area.top() + size / 2.0), Vec2::splat(size));
    let id = ui.scope_id().with(label);
    let response = ui.interact(knob_rect, id, Sense::click_and_drag()).on_hover_text(hover);

    if response.double_clicked() {
        set(setter, param, param.default_plain_value());
    } else if response.drag_started() {
        setter.begin_set_parameter(param);
        let start = param.unmodulated_normalized_value();
        ui.data_mut(|d| d.insert_temp(id, start));
    } else if response.dragged() {
        // Accumulate the drag separately, since the parameter rounds to its step size.
        let fine = ui.input(|i| i.modifiers.shift);
        let delta = -response.drag_delta().y / if fine { 1000.0 } else { 200.0 };
        let normalized = ui.data_mut(|d| {
            let value = d.get_temp_mut_or(id, param.unmodulated_normalized_value());
            *value = (*value + delta).clamp(0.0, 1.0);
            *value
        });
        setter.set_parameter_normalized(param, normalized);
    }
    if response.drag_stopped() {
        setter.end_set_parameter(param);
    }
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Slider, enabled, format!("{label}: {param}")));
    // With focus, the arrow keys and Page Up and Down turn the knob (ADR 0018). The filter keeps
    // egui from moving the focus with the same arrows.
    if response.has_focus() {
        let arrows = egui::EventFilter { horizontal_arrows: true, vertical_arrows: true, ..Default::default() };
        ui.memory_mut(|m| m.set_focus_lock_filter(response.id, arrows));
        let step = key_step(ui);
        if step != 0.0 {
            setter.begin_set_parameter(param);
            setter.set_parameter_normalized(param, stepped(param, param.unmodulated_normalized_value(), step));
            setter.end_set_parameter(param);
        }
    }

    let painter = ui.painter();
    let centre = knob_rect.center();
    let radius = size / 2.0 - 3.0;
    let (start, sweep) = (0.75 * PI, 1.5 * PI);
    let arc = |from: f32, to: f32| -> Vec<Pos2> {
        (0..=32)
            .map(|i| centre + Vec2::angled(start + sweep * (from + (to - from) * i as f32 / 32.0)) * radius)
            .collect()
    };
    let value = param.unmodulated_normalized_value();
    let accent = if !enabled {
        DIM
    } else if value < origin {
        NEGATIVE
    } else {
        ACCENT
    };
    painter.add(Path::line(arc(0.0, 1.0), Stroke::new(4.0, GRID)));
    painter.add(Path::line(arc(origin.min(value), origin.max(value)), Stroke::new(4.0, accent)));
    let hovered = response.hovered() || response.dragged();
    painter.circle_filled(centre, radius - 6.0, Color32::from_gray(if hovered { 70 } else { 55 }));
    if response.has_focus() {
        painter.circle_stroke(centre, radius + 3.0, Stroke::new(2.0, TEXT));
    }
    let angle = start + sweep * value;
    painter.line_segment(
        [centre + Vec2::angled(angle) * (radius - 14.0), centre + Vec2::angled(angle) * (radius - 7.0)],
        Stroke::new(3.0, if enabled { Color32::WHITE } else { DIM }),
    );
    painter.text(
        Pos2::new(area.center().x, knob_rect.bottom() + 5.0),
        Align2::CENTER_TOP,
        label,
        FontId::proportional(12.0),
        if enabled { Color32::from_gray(225) } else { DIM },
    );
    painter.text(
        Pos2::new(area.center().x, knob_rect.bottom() + 21.0),
        Align2::CENTER_TOP,
        param.to_string(),
        FontId::proportional(12.0),
        if enabled { LABEL } else { DIM },
    );
}

/// `value` moved by `step`, both normalized. A parameter with steps coarser than that (a choice,
/// or a whole number of degrees) would round straight back, so the step doubles until the value
/// changes, which lands on the neighbouring one.
fn stepped<P: Param>(param: &P, value: f32, step: f32) -> f32 {
    let mut step = step;
    let mut moved = (value + step).clamp(0.0, 1.0);
    while param.preview_plain(moved) == param.preview_plain(value) && moved > 0.0 && moved < 1.0 {
        step *= 2.0;
        moved = (value + step).clamp(0.0, 1.0);
    }
    moved
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::accessibility::contrast;

    #[test]
    fn text_colours_pass_contrast_on_every_panel() {
        let rgb = |c: Color32| [c.r(), c.g(), c.b()];
        for background in [BACKGROUND, PANEL, GRAPH] {
            for text in [LABEL, TEXT, DIM, NEGATIVE, ACCENT, REFERENCE] {
                let ratio = contrast(rgb(text), rgb(background));
                assert!(ratio >= 4.5, "{text:?} on {background:?}: {ratio:.2}");
            }
        }
    }

    #[test]
    fn the_keyboard_moves_stepped_parameters() {
        let params = FlangerParams::default();
        let phase = &params.stereo_phase;
        let at = phase.preview_normalized(90.0);
        assert_eq!(phase.preview_plain(stepped(phase, at, 0.001)), 91.0);
        assert_eq!(phase.preview_plain(stepped(phase, at, -0.001)), 89.0);
        let division = &params.division;
        let at = division.preview_normalized(crate::DivisionParam::Bar1);
        assert_eq!(division.preview_plain(stepped(division, at, 0.01)), crate::DivisionParam::HalfDotted);
    }
}
