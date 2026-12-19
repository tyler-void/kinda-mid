// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Maika Namuo

use super::processor::{BAND_COUNT, FULL_BAND, StereometerSnapshot};
use super::render::{
    CORR_LABEL_GAP, CORR_LABEL_H, CORR_LABEL_W, CORR_TRAIL_STEP, FixedTrail, StereometerParams,
};
use crate::persistence::settings::StereometerSettings;
use crate::util::color::color_to_rgba;
use crate::visuals::{
    options::{CorrelationMeterMode, CorrelationMeterSide, StereometerMode},
    palettes::{self, stereometer::SIZE as PALETTE_SIZE, stereometer::slot},
    render::common::{amplitude_y, paragraph},
};
use iced::advanced::text::Paragraph as _;
use iced::advanced::{graphics::text::Paragraph, text};
use iced::{Color, Point, Size};
use std::sync::Arc;

const CORR_LABEL_SIZE: f32 = 10.0;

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
        self.geometry.invalidate();
    }

    pub fn apply_snapshot(&mut self, snap: StereometerSnapshot) {
        self.geometry.invalidate();
        self.points = snap.points;
        let clock = self.trail_clock + snap.elapsed / CORR_TRAIL_STEP;
        self.trail_clock = clock.fract();
        let bands = 1 + BAND_COUNT * usize::from(self.settings.bands().analyzed());
        for (trail, &value) in self.trails[..bands].iter_mut().zip(&snap.correlations) {
            trail.advance(value, clock as usize);
        }
    }

    pub(in crate::visuals) fn is_quiescent(&self) -> bool {
        let bands =
            1 + BAND_COUNT * usize::from(self.settings.mode == StereometerMode::DotCloudBands);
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
            unipolar: s.unipolar && s.mode != StereometerMode::Lissajous,
            correlation_meter: s.correlation_meter,
            correlation_meter_side: if self.open_floor {
                CorrelationMeterSide::Arc
            } else {
                s.correlation_meter_side
            },
            trails: self.trails,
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
        renderer.draw_primitive(bounds, params);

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
