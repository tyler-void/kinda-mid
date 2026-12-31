// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Maika Namuo

use crate::beats::BeatsHandle;
use crate::domain::visuals::VisualKind;
use crate::persistence::settings::{SettingsHandle, WidthBasis};
use crate::ui::widgets::pane_grid::{self, Content as PaneContent, Pane};
use crate::visuals::halo::{HaloState, grain, halo};
use crate::visuals::registry::{VisualContent, VisualManager, VisualSlot};
use iced::widget::{MouseArea, Space, column, container, mouse_area, stack, text};
use iced::{Element, Length};
use std::cell::RefCell;

#[derive(Debug, Clone)]
pub enum VisualsMessage {
    PaneMoved(Pane, usize),
    PaneResized(pane_grid::ResizeWidths),
    PaneHovered(Option<Pane>),
    SettingsRequested(VisualKind),
}

pub(in crate::ui) fn visual_area(content: &VisualContent) -> MouseArea<'_, VisualsMessage> {
    mouse_area(content.render()).on_right_press(VisualsMessage::SettingsRequested(content.kind()))
}

pub struct VisualsPage {
    settings: SettingsHandle,
    panes: Vec<VisualSlot>,
    // The stacked layout's top visual, taken out of the grid; `grid` is what the pane grid shows.
    top: Option<VisualSlot>,
    grid: Vec<VisualSlot>,
    arrangement: Arrangement,
    share: u16,
    // Some while a lit backdrop is on; `look` says how it is drawn.
    halo: Option<RefCell<HaloState>>,
    look: LitBackdrop,
    beats: BeatsHandle,
    hovered_pane: Option<Pane>,
}

/// How a lit backdrop is drawn: the lava lamp or the Halo, coloured by the chord being played or
/// in 0.1's colours, swelling with the bass or, with
/// beat tracking, on the beats (drawn `beat_offset_ms` after they are captured).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LitBackdrop {
    pub lava: bool,
    pub chroma: bool,
    pub beats: bool,
    pub beat_offset_ms: i32,
}

/// How the main window arranges its visuals; the bar always uses a row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arrangement {
    Row,
    /// The spectrum on top, taking this percentage of the height.
    Stacked(u16),
    /// The open floor (docs/design/desk-deltas.md, Layout): the spectrum across the top, the
    /// scope across the whole bottom, the stereometer's half-disc behind it at the bottom centre.
    /// With the loudness meter on, its level reads small in the bottom right corner. It has no
    /// place for the others; with one of them shown it falls back to stacked.
    Open,
}

/// The open floor, in px of a 1440-px-tall window (each a share of the height): the spectrum's
/// floor at 56% (0.1 stacked: 60%); the stereometer a half-disc of radius 330 (a band that tall,
/// at the bottom), so its dome tops out at 1110; the scope's lane 770-1190, its baseline at 980
/// (68%): a loud swing (about half scale) ends just above the dome, only a near-full one dips
/// into it. (680-1100, clear of the dome at full scale, left a band of empty space under it.)
const OPEN_SHARE: u16 = 56;
const OPEN_SCOPE_LANE: [u16; 2] = [770, 1190];
const OPEN_STEREO_RADIUS: u16 = 330;
const OPEN_REFERENCE_HEIGHT: u16 = 1440;
/// The loudness readout's box, and how far it stays from the window's corner (px).
const OPEN_LEVEL_SIZE: [f32; 2] = [150.0, 56.0];
const OPEN_LEVEL_MARGIN: f32 = 22.0;

impl VisualsPage {
    pub fn new(settings: SettingsHandle, beats: BeatsHandle) -> Self {
        Self {
            settings,
            panes: Vec::new(),
            top: None,
            grid: Vec::new(),
            arrangement: Arrangement::Row,
            share: 60,
            halo: None,
            look: LitBackdrop::default(),
            beats,
            hovered_pane: None,
        }
    }

    pub fn update(&mut self, message: VisualsMessage, manager: &VisualManager) {
        match message {
            VisualsMessage::PaneResized(widths) => {
                let bases = widths.into_iter().filter_map(|(pane, basis)| {
                    let shown = self.panes.iter().any(|visual| visual.kind() == pane);
                    shown.then_some((pane, WidthBasis::new(basis)?))
                });
                self.settings.edit(|s| s.visuals.width_basis.extend(bases));
            }
            VisualsMessage::PaneMoved(pane, to) => {
                // Indices count within the grid; the stacked top visual stays in its slot.
                let mut shown: Vec<_> = self.grid.iter().map(VisualSlot::kind).collect();
                let Some(from) = shown.iter().position(|&kind| kind == pane) else {
                    return;
                };
                if from == to || to >= shown.len() {
                    return;
                }
                let moved = shown.remove(from);
                shown.insert(to, moved);
                let mut order = manager.order();
                // Shown visuals trade slots; hidden ones keep theirs.
                let slots = order.iter_mut().filter(|kind| shown.contains(kind));
                for (slot, &kind) in slots.zip(&shown) {
                    *slot = kind;
                }
                self.settings.edit(|s| s.visuals.order = order);
            }
            VisualsMessage::PaneHovered(pane) => self.hovered_pane = pane,
            VisualsMessage::SettingsRequested(_) => {}
        }
    }

    pub fn hovered_visual(&self) -> Option<VisualKind> {
        self.hovered_pane
            .filter(|&hovered| self.panes.iter().any(|visual| visual.kind() == hovered))
    }

    pub fn view(&self, reorder_enabled: bool) -> Element<'_, VisualsMessage> {
        let visuals = self.visuals_view(reorder_enabled);
        let Some(state) = &self.halo else {
            return visuals;
        };
        let spectrum = self
            .panes
            .iter()
            .find(|slot| slot.kind() == VisualKind::Spectrum)
            .map(|slot| &slot.content);
        // The grain goes last, over every layer, as grain on a print does.
        let LitBackdrop { lava, chroma, .. } = self.look;
        let open = self.arrangement == Arrangement::Open;
        stack![
            halo(state, spectrum, lava, open, chroma, &self.beats),
            visuals,
            grain()
        ]
        .into()
    }

    /// Turns the lit backdrop on (`Some`) or off; it keeps its clock while it stays on.
    pub(in crate::ui) fn set_halo(&mut self, backdrop: Option<LitBackdrop>) {
        if backdrop.is_some() != self.halo.is_some() {
            self.halo = backdrop.map(|_| RefCell::default());
        }
        self.look = backdrop.unwrap_or_default();
        self.beats
            .borrow_mut()
            .set(self.look.beats, self.look.beat_offset_ms);
    }

    fn visuals_view(&self, reorder_enabled: bool) -> Element<'_, VisualsMessage> {
        if self.panes.is_empty() {
            return container(text("enable some visuals to see them here (Ctrl+Shift+H)"))
                .center(Length::Fill)
                .into();
        }
        if self.arrangement == Arrangement::Open {
            return self.open_floor_view();
        }
        let grid = self.grid_view(reorder_enabled);
        let Some(top) = &self.top else {
            return grid;
        };
        let share = self.share;
        let top = mouse_area(container(visual_area(&top.content)).width(Length::Fill))
            .on_enter(VisualsMessage::PaneHovered(Some(top.kind())))
            .on_exit(VisualsMessage::PaneHovered(None));
        if self.grid.is_empty() {
            return top.into();
        }
        // The spectrum spans the whole window behind the row, with its plot (and floor) in the top
        // `share`, so dips can sink past the border instead of being cut. The row is drawn over it.
        let upper = container(top).width(Length::Fill).height(Length::Fill);
        let lower = column![
            Space::new().height(Length::FillPortion(share)),
            container(grid)
                .width(Length::Fill)
                .height(Length::FillPortion(100 - share)),
        ];
        stack![upper, lower].into()
    }

    /// The open floor: three layers over the window, back to front: the spectrum (its plot in
    /// the top 56%), the stereometer's band at the bottom, the scope's lane just above its dome.
    fn open_floor_view(&self) -> Element<'_, VisualsMessage> {
        let find = |kind| self.panes.iter().find(|slot| slot.kind() == kind);
        // The spectrum spans the window, as the stacked layout's top does; its plot (and floor)
        // sit in the top 56% through its overflow.
        let spectrum: Element<'_, VisualsMessage> = match find(VisualKind::Spectrum) {
            Some(slot) => container(
                mouse_area(container(visual_area(&slot.content)).width(Length::Fill))
                    .on_enter(VisualsMessage::PaneHovered(Some(slot.kind())))
                    .on_exit(VisualsMessage::PaneHovered(None)),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .into(),
            None => Space::new().into(),
        };
        stack![
            spectrum,
            open_layer(
                find(VisualKind::Stereometer),
                [
                    OPEN_REFERENCE_HEIGHT - OPEN_STEREO_RADIUS,
                    OPEN_REFERENCE_HEIGHT
                ],
            ),
            open_layer(find(VisualKind::Oscilloscope), OPEN_SCOPE_LANE),
            open_level(find(VisualKind::Loudness)),
        ]
        .into()
    }

    fn grid_view(&self, reorder_enabled: bool) -> Element<'_, VisualsMessage> {
        Element::new(pane_grid::PaneGrid::new(
            &self.grid,
            |visual| {
                (
                    visual.kind(),
                    PaneContent::new(
                        visual_area(&visual.content),
                        visual.min_width,
                        visual.width_basis.get(),
                    ),
                )
            },
            reorder_enabled.then_some(VisualsMessage::PaneMoved),
            VisualsMessage::PaneResized,
            VisualsMessage::PaneHovered,
        ))
    }

    pub(in crate::ui) fn show_slots<'a>(
        &mut self,
        slots: impl IntoIterator<Item = &'a VisualSlot>,
        exclude: impl Fn(VisualKind) -> bool,
    ) {
        let shown = slots
            .into_iter()
            .filter(|slot| slot.enabled && !exclude(slot.kind()));
        self.panes = shown.cloned().collect();
        self.arrange(self.arrangement);
    }

    /// Splits the shown visuals for `arrangement`; the stacked layout needs a spectrum to put on top.
    pub(in crate::ui) fn arrange(&mut self, arrangement: Arrangement) {
        // The open floor has places for the spectrum, the scope, the stereometer and a readout.
        let placeable = |kind| {
            matches!(
                kind,
                VisualKind::Spectrum
                    | VisualKind::Oscilloscope
                    | VisualKind::Stereometer
                    | VisualKind::Loudness
            )
        };
        let arrangement = match arrangement {
            Arrangement::Open if !self.panes.iter().all(|slot| placeable(slot.kind())) => {
                Arrangement::Stacked(OPEN_SHARE)
            }
            other => other,
        };
        self.arrangement = arrangement;
        let open = arrangement == Arrangement::Open;
        for slot in &self.panes {
            match &slot.content {
                VisualContent::Stereometer(state) => state.borrow_mut().set_open_floor(open),
                VisualContent::Spectrum(state) => state.borrow_mut().set_open_floor(open),
                VisualContent::Loudness(state) => state.borrow_mut().set_open_floor(open),
                _ => {}
            }
        }
        let top = match arrangement {
            Arrangement::Open => {
                self.share = OPEN_SHARE;
                self.panes
                    .iter()
                    .find(|slot| slot.kind() == VisualKind::Spectrum)
            }
            Arrangement::Stacked(share) => {
                self.share = share.clamp(1, 99);
                self.panes
                    .iter()
                    .find(|slot| slot.kind() == VisualKind::Spectrum)
            }
            Arrangement::Row => None,
        };
        self.top = top.cloned();
        // Only a spectrum stacked over other visuals has room to sink into.
        let below = match (arrangement, &self.top) {
            (Arrangement::Stacked(_) | Arrangement::Open, Some(_)) if self.panes.len() > 1 => {
                1.0 - f32::from(self.share) / 100.0
            }
            _ => 0.0,
        };
        for slot in &self.panes {
            if let VisualContent::Spectrum(state) = &slot.content {
                state.borrow_mut().set_overflow(below);
            }
        }
        self.grid = self
            .panes
            .iter()
            .filter(|slot| Some(slot.kind()) != self.top.as_ref().map(VisualSlot::kind))
            .cloned()
            .collect();
    }
}

/// The open floor's loudness readout, in the bottom right corner.
fn open_level(slot: Option<&VisualSlot>) -> Element<'_, VisualsMessage> {
    let Some(slot) = slot else {
        return Space::new().into();
    };
    let [width, height] = OPEN_LEVEL_SIZE;
    let readout = mouse_area(
        container(visual_area(&slot.content))
            .width(width)
            .height(height),
    )
    .on_enter(VisualsMessage::PaneHovered(Some(slot.kind())))
    .on_exit(VisualsMessage::PaneHovered(None));
    container(readout)
        .padding(OPEN_LEVEL_MARGIN)
        .align_right(Length::Fill)
        .align_bottom(Length::Fill)
        .into()
}

/// One layer of the open floor: `slot` in the bottom `share` of `of` parts of the window's height.
fn open_layer(slot: Option<&VisualSlot>, [top, bottom]: [u16; 2]) -> Element<'_, VisualsMessage> {
    let Some(slot) = slot else {
        return Space::new().into();
    };
    let area = mouse_area(container(visual_area(&slot.content)).width(Length::Fill))
        .on_enter(VisualsMessage::PaneHovered(Some(slot.kind())))
        .on_exit(VisualsMessage::PaneHovered(None));
    // Rows `top`..`bottom` of OPEN_REFERENCE_HEIGHT, as shares of the window's height. A gap
    // of no rows is left out: a FillPortion(0) child once kept a layer from drawing at all.
    let gap = |rows: u16| (rows > 0).then(|| Space::new().height(Length::FillPortion(rows)));
    let lane = container(area)
        .width(Length::Fill)
        .height(Length::FillPortion(bottom - top));
    column![]
        .push(gap(top))
        .push(lane)
        .push(gap(OPEN_REFERENCE_HEIGHT - bottom))
        .into()
}
