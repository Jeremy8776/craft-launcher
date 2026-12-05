//! Settings > AI agents > App access: the row with its Change button, and the modal that picks
//! which installed Craft apps agents can use (Jeremy's design, 05/12).
//!
//! Invariants: the modal edits a draft. Nothing changes until Done, which sends one
//! `McpSetAccess`; Cancel, Escape or a click outside drops the draft. The list is the installed
//! apps the backend says agents can work with, never the whole catalog.

use artcraft_launcher_core::CraftApp;
use artcraft_launcher_core::protocol::Command;
use egui::{RichText, Ui};

use crate::app::LauncherUi;
use crate::i18n::fmt;
use crate::settings_dialog::{note, setting_row};
use crate::settings_general::rows_card;
use crate::theme::{self, Tokens};
use crate::widgets::{self, Kind};

/// One app in the modal's list, and how many show before it scrolls.
const APP_ROW_H: f32 = 52.0;
const APPS_SHOWN: f32 = 6.0;
/// The space that puts a helper line under its checkbox's text.
const HELPER_INDENT: f32 = 26.0;

/// The choice being edited in the modal.
#[derive(Clone, Debug, Default)]
pub(crate) struct AccessDraft {
    all: bool,
    chosen: Vec<String>,
    filter: String,
}

/// A helper line under a radio button or checkbox, in line with its text.
fn helper(ui: &mut Ui, text: &str) {
    ui.horizontal(|ui| {
        ui.add_space(HELPER_INDENT);
        note(ui, text);
    });
}

impl LauncherUi {
    /// The "App access" card of Settings > AI agents: how many apps agents can use, and Change.
    pub(crate) fn agent_access_row(&mut self, ui: &mut Ui) {
        let t = Tokens::get(ui.ctx());
        let access = &self.mcp_agents.access;
        let total = access.apps.len().to_string();
        let allowed = access.apps.iter().filter(|app| app.allowed).count().to_string();
        let help = if access.all {
            fmt(tl!("All {count} installed apps. An app you install later is included."), &[("count", &total)])
        } else {
            fmt(tl!("{count} of {total} installed apps. New apps stay off until you turn them on."), &[("count", &allowed), ("total", &total)])
        };
        ui.add_space(24.0);
        ui.label(widgets::heading(tl!("App access"), 15.0, t.ink));
        ui.add_space(10.0);
        let mut open = false;
        rows_card(ui, |ui| {
            setting_row(ui, tl!("Apps agents can use"), &help, |ui, _| {
                open = widgets::labelled_button(ui, tl!("Change"), tl!("Change app access"), Kind::Secondary, 108.0).clicked();
            });
        });
        if open {
            let access = &self.mcp_agents.access;
            let chosen = access.apps.iter().filter(|app| app.allowed).map(|app| app.id.clone()).collect();
            self.agent_access = Some(AccessDraft { all: access.all, chosen, filter: String::new() });
        }
    }

    /// The App access modal, while its draft is open.
    pub(crate) fn agent_access_modal(&mut self, ctx: &egui::Context) {
        let Some(mut draft) = self.agent_access.take() else {
            return;
        };
        let t = Tokens::get(ctx);
        let apps = self.mcp_agents.access.apps.clone();
        let frame =
            egui::Frame::new().fill(t.bg).stroke(egui::Stroke::new(1.0, t.line_strong)).shadow(theme::shadow(&t)).inner_margin(theme::PAD as i8);
        let (mut done, mut cancel) = (false, false);
        let response = crate::sheet::modal(egui::Id::unique("agent-access")).frame(frame).show(ctx, |ui| {
            ui.set_width(520.0f32.min(ctx.content_rect().width() - 80.0));
            ui.label(RichText::new(tl!("App access")).size(18.0).family(theme::semibold()).color(t.ink_strong));
            note(ui, tl!("Choose which Craft apps AI agents can use."));
            ui.add_space(12.0);
            ui.radio_value(&mut draft.all, true, tl!("All installed apps"));
            helper(ui, tl!("Includes apps you install later."));
            ui.add_space(6.0);
            ui.radio_value(&mut draft.all, false, tl!("Only apps I choose"));
            helper(ui, tl!("New apps stay off until you turn them on."));
            ui.add_space(12.0);
            ui.add_enabled_ui(!draft.all, |ui| {
                let hint = tl!("Search installed apps");
                ui.add(egui::TextEdit::singleline(&mut draft.filter).id_salt("agent-access-search").hint_text(hint).desired_width(f32::INFINITY))
                    .accessible_name(hint);
                ui.add_space(8.0);
                let needle = draft.filter.trim().to_lowercase();
                let height = (APPS_SHOWN * APP_ROW_H).min(ctx.content_rect().height() * 0.4);
                egui::ScrollArea::vertical().id_salt("agent-access-apps").max_height(height).auto_shrink([false, true]).show(ui, |ui| {
                    let mut shown = 0;
                    for app in apps.iter().filter(|app| needle.is_empty() || app.name.to_lowercase().contains(&needle)) {
                        shown += 1;
                        let mut on = draft.all || draft.chosen.contains(&app.id);
                        if ui.checkbox(&mut on, &app.name).changed() {
                            draft.chosen.retain(|id| id != &app.id);
                            if on {
                                draft.chosen.push(app.id.clone());
                            }
                        }
                        if let Some(known) = CraftApp::by_id(&app.id) {
                            helper(ui, crate::i18n::tr_ctx(crate::i18n::current(), known.id, known.tagline));
                        }
                        ui.add_space(8.0);
                    }
                    if shown == 0 {
                        let none =
                            if apps.is_empty() { tl!("No installed Craft app works with agents yet.") } else { tl!("No app matches the search.") };
                        note(ui, none);
                    }
                });
            });
            ui.add_space(8.0);
            let count = if draft.all { apps.len() } else { apps.iter().filter(|app| draft.chosen.contains(&app.id)).count() };
            note(ui, &fmt(tl!("{count} of {total} apps"), &[("count", &count.to_string()), ("total", &apps.len().to_string())]));
            ui.add_space(10.0);
            // A row: a right-to-left layout straight in the column would fill the height left.
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    done = widgets::button(ui, tl!("Done"), Kind::Primary, 108.0).clicked();
                    cancel = widgets::button(ui, tl!("Cancel"), Kind::Secondary, 108.0).clicked();
                });
            });
        });
        if done {
            self.act_command(Command::McpSetAccess { all: draft.all, apps: draft.chosen });
        } else if !(cancel || response.should_close()) {
            self.agent_access = Some(draft);
        }
    }
}
