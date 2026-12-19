// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Maika Namuo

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
    hovered_pane: Option<Pane>,
}

/// How a lit backdrop is drawn: the lava lamp or the Halo, coloured by the chord being played or
/// in 0.1's colours.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LitBackdrop {
    pub lava: bool,
    pub chroma: bool,
}

/// How the main window arranges its visuals; the bar always uses a row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arrangement {
    Row,
    /// The spectrum on top, taking this percentage of the height.
    Stacked(u16),
}

impl VisualsPage {
    pub fn new(settings: SettingsHandle) -> Self {
        Self {
            settings,
            panes: Vec::new(),
            top: None,
            grid: Vec::new(),
            arrangement: Arrangement::Row,
            share: 60,
            halo: None,
            look: LitBackdrop::default(),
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
        let LitBackdrop { lava, chroma } = self.look;
        stack![halo(state, spectrum, lava, chroma), visuals, grain()].into()
    }

    /// Turns the lit backdrop on (`Some`) or off; it keeps its clock while it stays on.
    pub(in crate::ui) fn set_halo(&mut self, backdrop: Option<LitBackdrop>) {
        if backdrop.is_some() != self.halo.is_some() {
            self.halo = backdrop.map(|_| RefCell::default());
        }
        self.look = backdrop.unwrap_or_default();
    }

    fn visuals_view(&self, reorder_enabled: bool) -> Element<'_, VisualsMessage> {
        if self.panes.is_empty() {
            return container(text("enable some visuals to see them here (Ctrl+Shift+H)"))
                .center(Length::Fill)
                .into();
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
        self.arrangement = arrangement;
        let top = match arrangement {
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
            (Arrangement::Stacked(_), Some(_)) if self.panes.len() > 1 => {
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
