//! What a catalogue page shows around its listing, the same on every page (Apps, Nightly, Fonts,
//! Extensions): the removable filter chips under the toolbar, and what stands in for the listing
//! when there is nothing to list ([`empty`]). A page supplies only the text and acts on the click.
//!
//! Invariants: colours come only from [`Tokens`]; a chip's accessible name is its text followed
//! by " ×"; the stand-in is centred in the page's column.

use egui::{RichText, Ui};

use crate::theme::Tokens;
use crate::widgets;

/// Clear space above a stand-in for the listing.
const STAND_IN_TOP: f32 = 40.0;

/// One active filter as a removable chip: `text` and a "×". Returns whether it was pressed, which
/// removes the filter. The one place a page rounds a corner: 2 px.
pub(crate) fn chip(ui: &mut Ui, text: &str) -> bool {
    ui.add(egui::Button::new(RichText::new(format!("{text} ×")).size(12.0)).corner_radius(2.0)).clicked()
}

/// The link after the chips that removes every filter. Returns whether it was pressed.
pub(crate) fn clear_all(ui: &mut Ui) -> bool {
    ui.link(tl!("Clear all")).clicked()
}

/// What a page shows when nothing matches: `text`, centred and muted.
pub(crate) fn empty(ui: &mut Ui, text: &str) {
    let t = Tokens::get(ui.ctx());
    ui.add_space(STAND_IN_TOP);
    ui.vertical_centered(|ui| {
        widgets::hud(ui, text, t.muted);
    });
}
