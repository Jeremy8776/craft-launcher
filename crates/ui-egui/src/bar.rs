//! Toolbar controls: the refresh button.
//!
//! Invariants: every colour comes from [`Tokens`]; nothing here owns state, the caller passes the
//! value in.

use egui::{CornerRadius, Rect, Sense, Ui, vec2};

use crate::settings::ViewMode;
use crate::theme::{self, Tokens};

/// Grid and table as two square icons in one hairline box; the chosen one is inverted. In a
/// right-to-left parent they still read grid, then table.
pub fn view_toggle(ui: &mut Ui, view: &mut ViewMode, tips: [&str; 2]) {
    let t = Tokens::get(ui.ctx());
    let rtl = ui.layout().prefer_right_to_left();
    let mut modes = [(ViewMode::Grid, tips[0]), (ViewMode::Table, tips[1])];
    if rtl {
        modes.reverse();
    }
    let mut rects = Vec::with_capacity(2);
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        for (mode, tip) in modes {
            let on = *view == mode;
            let (rect, resp) = ui.allocate_exact_size(vec2(theme::CONTROL_H, theme::CONTROL_H), Sense::click());
            let (fill, ink) = match (on, resp.hovered()) {
                (true, _) => (t.invert_bg, t.invert_fg),
                (false, true) => (t.sunken, t.ink_strong),
                (false, false) => (egui::Color32::TRANSPARENT, t.muted),
            };
            let p = ui.painter();
            p.rect_filled(rect, CornerRadius::ZERO, fill);
            let c = rect.center();
            match mode {
                ViewMode::Grid => {
                    for (dx, dy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                        p.rect_filled(Rect::from_center_size(c + vec2(dx * 3.75, dy * 3.75), vec2(6.0, 6.0)), CornerRadius::ZERO, ink);
                    }
                }
                ViewMode::Table => {
                    for dy in [-5.0, 0.0, 5.0] {
                        p.rect_filled(Rect::from_center_size(c + vec2(0.0, dy), vec2(15.0, 2.5)), CornerRadius::ZERO, ink);
                    }
                }
            }
            resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, tip));
            if resp.on_hover_text(tip).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                *view = mode;
            }
            rects.push(rect);
        }
    });
    if let (Some(first), Some(last)) = (rects.first(), rects.last()) {
        let p = ui.painter();
        p.rect_stroke(first.union(*last), CornerRadius::ZERO, t.hairline(), egui::StrokeKind::Inside);
        for r in rects.iter().skip(1) {
            let x = if rtl { r.right() } else { r.left() };
            p.vline(x, first.top()..=first.bottom(), t.hairline());
        }
    }
}

/// A square icon control in the same hairline box as the refresh control, lit the same way on
/// hover. `glyph` is a name [`crate::icons::glyph`] knows; `tip` is its accessible name and hover text.
pub fn icon_button(ui: &mut Ui, glyph: &str, tip: &str) -> egui::Response {
    let t = Tokens::get(ui.ctx());
    let size = 36.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    let hovered = resp.hovered();
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::ZERO, if hovered { t.hover } else { t.control });
    p.rect_stroke(rect, CornerRadius::ZERO, t.hairline(), egui::StrokeKind::Inside);
    if let Some(icon) = crate::icons::glyph(glyph) {
        egui::Image::new(icon)
            .tint(if hovered { t.ink_strong } else { t.muted })
            .paint_at(ui, Rect::from_center_size(rect.center(), vec2(16.0, 16.0)));
    }
    crate::widgets::paint_focus(ui, &resp, &t);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), tip));
    resp.on_hover_text(tip).on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// The card order's lock, joined to Sort: a square filled like the Sort box, inverted while the
/// order is unlocked (Jeremy, 05/12: unlocked is the lit state), with a closed or an open padlock
/// so colour is not the only sign. `name` is its accessible name, selected while unlocked; `tip`
/// says what a click does.
pub fn lock_toggle(ui: &mut Ui, locked: bool, name: &str, tip: &str) -> egui::Response {
    use crate::widgets::Glyph;
    let t = Tokens::get(ui.ctx());
    let (rect, resp) = ui.allocate_exact_size(vec2(36.0, 36.0), Sense::click());
    let (fill, ink) = match (locked, resp.hovered()) {
        (false, _) => (t.invert_bg, t.invert_fg),
        (true, true) => (t.hover, t.ink_strong),
        (true, false) => (t.sunken, t.muted),
    };
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::ZERO, fill);
    p.rect_stroke(rect, CornerRadius::ZERO, t.hairline(), egui::StrokeKind::Inside);
    crate::widgets::paint_glyph(p, rect, if locked { Glyph::Lock } else { Glyph::LockOpen }, ink);
    crate::widgets::paint_focus(ui, &resp, &t);
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), !locked, name));
    resp.on_hover_text(tip).on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// The toolbar's Update all button, joined to the refresh control on its right. The Apps and
/// Nightly toolbars both draw it; each page starts its own updates on a click. `updates` is how
/// many apps it would update.
pub fn update_all_button(ui: &mut Ui, updates: usize) -> egui::Response {
    use crate::i18n::fmt;
    let count = updates.to_string();
    let label = if updates == 1 { tl!("Update 1 app").to_string() } else { fmt(tl!("Update all ({count})"), &[("count", &count)]) };
    // The button shows "Update all", so its accessible name starts with that caption.
    let name = fmt(tl!("Update all ({count})"), &[("count", &count)]);
    let size = vec2(104.0 + crate::widgets::JOINED_OVERLAP, 36.0);
    crate::widgets::sized_button(ui, tl!("Update all"), &name, crate::widgets::Kind::Toolbar, size).on_hover_text(label)
}

/// The refresh control: a square in the same hairline box as the grid/table switch, and lit the
/// same way on hover (sunken; the switch keeps inverted for the chosen view). While `busy` it shows
/// a spinner and ignores clicks. In a disabled `ui` it reports itself disabled too.
pub fn refresh_button(ui: &mut Ui, tip: &str, busy: bool) -> egui::Response {
    let t = Tokens::get(ui.ctx());
    let size = 36.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), if busy { Sense::hover() } else { Sense::click() });
    let hovered = resp.hovered() && !busy;
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::ZERO, if hovered { t.hover } else { t.control });
    p.rect_stroke(rect, CornerRadius::ZERO, t.hairline(), egui::StrokeKind::Inside);
    if busy {
        egui::Spinner::new().size(16.0).color(t.muted).paint_at(ui, Rect::from_center_size(rect.center(), vec2(16.0, 16.0)));
    } else if let Some(icon) = crate::icons::glyph("refresh-cw") {
        egui::Image::new(icon)
            .tint(if hovered { t.ink_strong } else { t.muted })
            .paint_at(ui, Rect::from_center_size(rect.center(), vec2(16.0, 16.0)));
    }
    crate::widgets::paint_focus(ui, &resp, &t);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, !busy && ui.is_enabled(), tip));
    let resp = resp.on_hover_text(tip);
    if busy { resp } else { resp.on_hover_cursor(egui::CursorIcon::PointingHand) }
}
