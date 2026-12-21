// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Maika Namuo

use super::processor::{BAND_COUNT, FULL_BAND, FieldFrame, StereometerSnapshot};
use super::render::{
    CORR_LABEL_GAP, CORR_LABEL_H, CORR_LABEL_W, CORR_TRAIL_STEP, FIELD_LABEL_GAP, FieldParams,
    FixedTrail, StereometerParams,
};
use crate::persistence::settings::StereometerSettings;
use crate::util::color::color_to_rgba;
use crate::visuals::{
    options::{CorrelationMeterMode, CorrelationMeterSide, StereometerMode},
    palettes::{
        self,
        stereometer::{SIZE as PALETTE_SIZE, slot},
    },
    render::common::{amplitude_y, paragraph},
};
use iced::advanced::text::Paragraph as _;
use iced::advanced::{graphics::text::Paragraph, text};
use iced::{Color, Point, Size};
use std::sync::Arc;

const CORR_LABEL_SIZE: f32 = 10.0;
// Below this the field's rim has settled to its quiet width.
const FIELD_QUIET_LOUDNESS: f32 = 1.0e-3;

crate::macros::default_struct! {
    pub(crate) struct StereometerState {
        points: [Arc<[(f32, f32)]>; BAND_COUNT + 1] = Default::default(),
        trails: [FixedTrail; BAND_COUNT + 1] = Default::default(),
        trail_clock: f32 = 0.0,
        palette: [Color; PALETTE_SIZE] = palettes::stereometer::COLORS,
        settings: StereometerSettings = StereometerSettings::default(),
        // On the open floor (docs/design/desk-deltas.md, Layout): behind the scope, so its dots
        // are dimmer and the correlation is the outer arc's tint, not a bar.
        open_floor: bool = false,
        labels: [Paragraph; 3] = ["+1", "0", "-1"].map(|label| {
            paragraph(label, CORR_LABEL_SIZE, Size::new(CORR_LABEL_W, CORR_LABEL_H))
        }),
        field: Option<FieldFrame> = None,
        correlation: f32 = 0.0,
        side_labels: [Paragraph; 2] = ["L", "R"].map(|label| {
            paragraph(label, CORR_LABEL_SIZE, Size::new(CORR_LABEL_W, CORR_LABEL_H))
        }),
        geometry: crate::visuals::GeometryKey = crate::visuals::GeometryKey::new(),
        grid: crate::visuals::GeometryKey = crate::visuals::GeometryKey::new(),
    }
}

impl StereometerState {
    pub fn update_view_settings(&mut self, s: &StereometerSettings) {
        if self.settings.bands().analyzed() != s.bands().analyzed() {
            self.trails[1..].fill(FixedTrail::default());
        }
        self.settings = *s;
        self.geometry.invalidate();
        self.grid.invalidate();
    }

    crate::visuals::palette_setter!(stereometer => geometry, grid);

    pub fn reset_audio(&mut self) {
        self.points = Default::default();
        (self.trails, self.trail_clock) = Default::default();
        (self.field, self.correlation) = (None, 0.0);
        self.geometry.invalidate();
    }

    pub fn apply_snapshot(&mut self, snap: StereometerSnapshot) {
        self.geometry.invalidate();
        self.points = snap.points;
        self.field = snap.field;
        self.correlation = snap.correlations[FULL_BAND];
        let clock = self.trail_clock + snap.elapsed / CORR_TRAIL_STEP;
        self.trail_clock = clock.fract();
        let bands = 1 + BAND_COUNT * usize::from(self.settings.bands().analyzed());
        for (trail, &value) in self.trails[..bands].iter_mut().zip(&snap.correlations) {
            trail.advance(value, clock as usize);
        }
    }

    pub(in crate::visuals) fn is_quiescent(&self) -> bool {
        let field = self.field_params();
        let bands = 1 + BAND_COUNT
            * usize::from(self.settings.mode == StereometerMode::DotCloudBands || field.is_some());
        if field.is_some_and(|field| field.loudness > FIELD_QUIET_LOUDNESS) {
            return false;
        }
        let trails = match self.settings.correlation_meter {
            CorrelationMeterMode::Off => 0,
            CorrelationMeterMode::SingleBand => 1,
            CorrelationMeterMode::MultiBand => BAND_COUNT + 1,
        };
        self.points[..bands].iter().all(|points| {
            !points.is_empty()
                && points
                    .iter()
                    .all(|&(left, right)| left == 0.0 && right == 0.0)
        }) && self.trails[..trails]
            .iter()
            .all(|trail| !trail.is_empty() && trail.iter().all(|value| *value == 0.0))
    }

    // The field once the processor feeds it; 0.1 until then.
    fn field_params(&self) -> Option<FieldParams> {
        let frame = self.field.filter(|_| self.settings.field)?;
        Some(FieldParams {
            window: frame.window,
            trail: frame.trail,
            loudness: frame.loudness,
            correlation: self.correlation,
        })
    }

    /// Whether it sits on the open floor, behind the scope.
    pub(crate) fn set_open_floor(&mut self, open: bool) {
        if open != self.open_floor {
            self.open_floor = open;
            self.geometry.invalidate();
            self.grid.invalidate();
        }
    }

    pub fn visual_params(&self, bounds: iced::Rectangle) -> Option<StereometerParams> {
        // The open floor's dots are at 42% where 0.1's are at 55%: it sits behind the scope.
        const OPEN_FLOOR_DOTS: f32 = 0.42 / 0.55;
        let s = &self.settings;
        if self.points[FULL_BAND].is_empty() {
            return None;
        }
        let mut palette = self.palette.map(color_to_rgba);
        if self.open_floor {
            for dots in std::iter::once(slot::TRACE).chain(slot::BANDS..PALETTE_SIZE) {
                palette[dots][3] *= OPEN_FLOOR_DOTS;
            }
        }
        Some(StereometerParams {
            geometry: self.geometry,
            grid: self.grid,
            bounds,
            points: self.points.clone(),
            palette,
            mode: s.mode,
            scale: s.scale,
            dot_radius: s.dot_radius.get(),
            rotation: s.rotation.get(),
            flip: s.flip,
            unipolar: s.unipolar && (s.mode != StereometerMode::Lissajous || s.field),
            correlation_meter: s.correlation_meter,
            correlation_meter_side: if self.open_floor {
                CorrelationMeterSide::Arc
            } else {
                s.correlation_meter_side
            },
            trails: self.trails,
            field: self.field_params(),
        })
    }
}

crate::visuals::visualization_widget!(
    Stereometer,
    StereometerState,
    |this, renderer, theme, bounds| {
        let state = this.state.borrow();
        let Some(params) = state.visual_params(bounds) else {
            return;
        };
        let side = params.correlation_meter_side;
        let (_, meter) = params.meter_layout();
        let base = params.field_base();
        renderer.draw_primitive(bounds, params);

        // The field's only text: a faint L and R at the ends of the base, in the rim's ink. While
        // the bass is drawn as its delay embedding (Takens: the source is mono), L and R mean
        // nothing on that axis, so they fade out with it.
        if let Some((y, [left, right], left_is_l)) = base {
            let mono = state.field.map_or(0.0, |field| field.mono);
            let color = state.palette[slot::CORR_CENTER].scale_alpha(1.0 - mono);
            let [l, r] = &state.side_labels;
            let (on_left, on_right) = if left_is_l { (l, r) } else { (r, l) };
            for (label, x, align_right) in [(on_left, left, false), (on_right, right, true)] {
                let size = label.min_bounds();
                let x = if align_right { x - size.width } else { x };
                let y = y - size.height - FIELD_LABEL_GAP;
                text::Renderer::fill_paragraph(renderer, label, Point::new(x, y), color, bounds);
            }
        }

        if let Some(meter) = meter.filter(|meter| meter.width > 0.0 && meter.height > 0.0) {
            let left = side == CorrelationMeterSide::Left;
            let x = if left {
                meter.x + meter.width + CORR_LABEL_GAP
            } else {
                meter.x - CORR_LABEL_GAP
            };
            let color = theme.extended_palette().background.base.text;
            for (label, value) in state.labels.iter().zip([1.0, 0.0, -1.0]) {
                let size = label.min_bounds();
                let x = if left { x } else { x - size.width };
                let y = amplitude_y(meter, value) - size.height * 0.5;
                text::Renderer::fill_paragraph(renderer, label, Point::new(x, y), color, bounds);
            }
        }
    }
);
