//! Read-only project discovery. All platform-specific transport belongs to the backend.
use artcraft_launcher_core::extensions::{CatalogPage, CatalogReply, MARKETPLACE};
use artcraft_launcher_core::protocol::Backend;
use egui::Ui;

use crate::i18n::fmt;
use crate::theme::Tokens;
use crate::widgets;

mod parts;

/// The page's three views. Only Discover has a source today: the launcher does not install or
/// track extensions, so Installed and Updates say so instead of showing a count.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Tab {
    #[default]
    Discover,
    Installed,
    Updates,
}

#[derive(Default)]
pub(crate) struct Extensions {
    pending: Option<CatalogReply>,
    page: Option<Result<CatalogPage, String>>,
    offset: u32,
    pub(crate) filter: String,
    publisher: Option<bool>,
    host: String,
    category: String,
    list: bool,
    kind: String,
    expanded_shelves: [bool; 2],
    detail: Option<(String, String)>,
    installed: Option<Vec<String>>,
    pub(crate) tab: Tab,
}

impl Extensions {
    pub fn browse_themes(&mut self) {
        self.tab = Tab::Discover;
        self.filter.clear();
        self.publisher = None;
        self.host.clear();
        self.category.clear();
        self.kind = "theme".to_owned();
    }

    pub fn load(&mut self, ctx: &egui::Context, backend: &dyn Backend) {
        // Discover ranks and groups the whole catalog, so this follows `next_offset` until the
        // catalog ends or 240 listings are held; past that the Previous and Next buttons page.
        let wanted = match &self.page {
            None => Some(self.offset),
            Some(Ok(page)) => page.next_offset.filter(|next| *next as usize >= self.offset as usize + page.items.len() && page.items.len() < 240),
            Some(Err(_)) => None,
        };
        if let Some(offset) = wanted
            && self.pending.is_none()
        {
            match backend.extension_catalog(offset) {
                Ok(rx) => self.pending = Some(rx),
                Err(message) => self.page = Some(Err(message)),
            }
        }
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Ok(Ok(mut more)) => match &mut self.page {
                    Some(Ok(page)) => {
                        // An empty page ends the catalog, whatever offset it names next.
                        page.next_offset = if more.items.is_empty() { None } else { more.next_offset };
                        page.total = more.total.or(page.total);
                        page.items.append(&mut more.items);
                    }
                    _ => self.page = Some(Ok(more)),
                },
                Ok(Err(message)) => self.page = Some(Err(message)),
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(100));
                    return;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.page = Some(Err(tl!("Connection lost").to_owned())),
            }
            self.pending = None;
            ctx.request_repaint();
        }
    }

    pub fn search(&self, query: &str) -> Vec<(String, String)> {
        let Some(Ok(page)) = &self.page else {
            return Vec::new();
        };
        let mut hits: Vec<_> = page
            .items
            .iter()
            .filter_map(|r| {
                let rank = crate::views::search_rank(&r.name, query)?;
                Some((std::cmp::Reverse(rank), r.name.clone(), r.summary.clone()))
            })
            .collect();
        hits.sort_unstable();
        hits.into_iter().take(3).map(|(_, name, summary)| (name, summary)).collect()
    }

    pub fn fixture(&mut self, catalog: CatalogPage, installed: Vec<String>) {
        self.page = Some(Ok(catalog));
        self.installed = Some(installed);
    }

    /// Whether the chosen tab has nothing behind it: Updates always, and Installed until a
    /// backend reports what is installed. The page then says so instead of listing anything.
    fn untracked(&self) -> bool {
        match self.tab {
            Tab::Discover => false,
            Tab::Installed => self.installed.is_none(),
            Tab::Updates => true,
        }
    }

    /// The tabs and the catalog controls: the page's toolbar in the shared scrolling shell.
    pub fn toolbar(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            // A count shows only when something reports it; no source means no number.
            let installed = self.installed.as_ref().map(|installed| (installed.len(), None));
            let choices = [
                (Tab::Discover, widgets::Cell { label: tl!("Discover"), tip: tl!("Discover"), count: None }),
                (Tab::Installed, widgets::Cell { label: tl!("Installed"), tip: tl!("Installed"), count: installed }),
                (Tab::Updates, widgets::Cell { label: tl!("Updates"), tip: tl!("Updates"), count: None }),
            ];
            widgets::cells(ui, &mut self.tab, &choices);
            if widgets::button(ui, "craft.ing ↗", widgets::Kind::Secondary, 0.0).clicked() {
                widgets::open_external_link(ui.ctx(), MARKETPLACE);
            }
            if !cfg!(target_arch = "wasm32") {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if let Some(icon) = crate::icons::glyph(if self.list { "list" } else { "layout-grid" })
                        && widgets::nav_icon(ui, icon, tl!("View"), 36.0, false).clicked()
                    {
                        self.list = !self.list;
                    }
                    let active =
                        usize::from(self.publisher.is_some()) + [&self.host, &self.category, &self.filter].iter().filter(|v| !v.is_empty()).count();
                    crate::filter_panel::button(ui, active, |ui| self.filters(ui));
                    let kinds: std::collections::BTreeSet<_> = self
                        .page
                        .as_ref()
                        .and_then(|p| p.as_ref().ok())
                        .into_iter()
                        .flat_map(|page| &page.items)
                        .map(|p| p.details.kind.as_str())
                        .filter(|s| !s.is_empty())
                        .collect();
                    egui::ComboBox::from_id_salt("extension-kind")
                        .selected_text(if self.kind.is_empty() { tl!("All types") } else { &self.kind })
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut self.kind, String::new(), tl!("All"));
                            for kind in kinds {
                                ui.selectable_value(&mut self.kind, kind.to_owned(), kind);
                            }
                        })
                        .response
                        .accessible_name(tl!("All types"));
                    if let Some(Ok(page)) = &self.page
                        && !self.untracked()
                    {
                        let count = if self.tab == Tab::Installed { self.installed.as_ref().map(Vec::len) } else { page.total };
                        if let Some(count) = count {
                            ui.small(fmt(tl!("{count} extensions"), &[("count", &count.to_string())]));
                        }
                    }
                });
            }
        });
    }

    /// The chosen tab's content, below the toolbar. The shell owns the scrolling.
    pub fn body(&mut self, ui: &mut Ui, backend: &dyn Backend) {
        if cfg!(target_arch = "wasm32") {
            return;
        }
        let t = Tokens::get(ui.ctx());
        if self.untracked() {
            ui.label(egui::RichText::new(tl!("The launcher lists extensions from craft.ing. It does not install or track them yet.")).color(t.muted));
            return;
        }
        self.load(ui.ctx(), backend);
        if self.pending.is_some() {
            ui.spinner();
            return;
        }
        let Some(Ok(page)) = &self.page else {
            if let Some(Err(message)) = &self.page {
                ui.label(message);
            }
            if ui.button(tl!("Retry")).clicked() {
                self.page = None;
            }
            return;
        };
        if self.publisher.is_some() || [&self.host, &self.category, &self.kind, &self.filter].iter().any(|s| !s.is_empty()) {
            ui.horizontal_wrapped(|ui| {
                for value in [&mut self.host, &mut self.category, &mut self.kind, &mut self.filter] {
                    if !value.is_empty() && ui.button(format!("{value} ×")).clicked() {
                        value.clear();
                    }
                }
                if let Some(official) = self.publisher
                    && ui.button(format!("{} ×", if official { tl!("Official") } else { tl!("Community") })).clicked()
                {
                    self.publisher = None;
                }
            });
            ui.add_space(12.0);
        }
        let installed_only = self.tab == Tab::Installed;
        let filter = self.filter.trim().to_lowercase();
        let visible: Vec<_> = page
            .items
            .iter()
            .filter(|p| {
                (!installed_only || self.installed.as_ref().is_some_and(|ids| ids.contains(&p.path_slug)))
                    && self.publisher.is_none_or(|official| official == p.details.official)
                    && (self.category.is_empty() || p.details.category.as_deref() == Some(self.category.as_str()))
                    && (self.host.is_empty() || p.compatibility.iter().any(|c| c.host.eq_ignore_ascii_case(&self.host)))
                    && (self.kind.is_empty() || self.kind.eq_ignore_ascii_case(&p.details.kind))
                    && (p.name.to_lowercase().contains(&filter)
                        || p.namespace.display_name.to_lowercase().contains(&filter)
                        || p.compatibility.iter().any(|c| c.host.to_lowercase().contains(&filter)))
            })
            .collect();
        // The Filters popover shows this count beside Done.
        ui.data_mut(|d| d.insert_temp(egui::Id::unique("extensions-matching"), visible.len()));
        ui.scope(|ui| {
            ui.set_width(ui.available_width());
            if visible.is_empty() {
                ui.label(tl!("No matching extensions"));
                return;
            }
            if (installed_only || self.list) && ui.available_width() >= 900.0 {
                Self::listing_table(ui, &visible, &t, &mut self.detail);
                return;
            }
            if installed_only || self.list {
                for item in visible {
                    egui::Frame::new().fill(t.surface).stroke(t.hairline()).inner_margin(16).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.set_width(ui.available_width() * 0.40);
                                ui.strong(&item.name);
                                ui.small(&item.summary);
                                Self::project_link(ui, item);
                            });
                            ui.vertical(|ui| {
                                ui.set_width(240.0_f32.min(ui.available_width() * 0.4));
                                for host in &item.compatibility {
                                    ui.small(&host.host);
                                }
                            });
                            ui.label(item.details.version.as_deref().unwrap_or_default());
                            if let Some(rating) = item.details.rating_average {
                                ui.small(format!("{rating:.1} / 5"));
                            }
                        });
                    });
                }
                return;
            }
            ui.spacing_mut().item_spacing.x = 24.0;
            let cols = ((ui.available_width() + 24.0) / 560.0).floor().clamp(1.0, 6.0) as usize;
            let browsing = filter.is_empty() && self.host.is_empty() && self.kind.is_empty() && self.category.is_empty() && self.publisher.is_none();
            let spotlight = if cols > 1 && browsing {
                // A rating counts once three people have reviewed, so one five-star review does not lead the page.
                visible.iter().copied().find(|item| item.details.featured).or_else(|| {
                    visible
                        .iter()
                        .copied()
                        .filter(|item| item.details.review_count >= 3)
                        .filter_map(|item| item.details.rating_average.map(|score| (item, score)))
                        .max_by(|a, b| a.1.total_cmp(&b.1))
                        .map(|(item, _)| item)
                })
            } else {
                None
            };
            if let Some(spotlight) = spotlight {
                ui.horizontal_top(|ui| {
                    let width = ui.available_width() - 24.0;
                    ui.vertical(|ui| {
                        ui.set_width(width * (880.0 / 1340.0));
                        Self::spotlight(ui, spotlight, &t, &mut self.detail);
                    });
                    ui.vertical(|ui| {
                        ui.set_width(width * (460.0 / 1340.0));
                        egui::Frame::new().fill(t.surface).stroke(t.hairline()).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.set_min_height(250.0);
                            ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                            let span = ui.max_rect().x_range();
                            let row_width = ui.available_width();
                            ui.allocate_ui_with_layout(egui::vec2(row_width, 46.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                ui.set_min_height(46.0);
                                ui.add_space(22.0);
                                ui.label(egui::RichText::new(tl!("Top rated")).size(15.0).strong().color(t.ink_strong));
                            });
                            let mut ranked = visible.clone();
                            ranked.sort_by(|a, b| {
                                b.details.rating_average.unwrap_or_default().total_cmp(&a.details.rating_average.unwrap_or_default())
                            });
                            for (index, item) in ranked
                                .into_iter()
                                .filter(|item| item.details.rating_average.is_some() && item.details.review_count >= 3)
                                .take(4)
                                .enumerate()
                            {
                                let row =
                                    ui.allocate_ui_with_layout(egui::vec2(row_width, 51.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                        ui.set_min_height(51.0);
                                        ui.spacing_mut().item_spacing.x = 12.0;
                                        ui.add_space(22.0);
                                        ui.label(egui::RichText::new(format!("{:02}", index + 1)).family(crate::theme::mono()).color(t.muted));
                                        let shape = match item.details.kind.to_ascii_lowercase().as_str() {
                                            "theme" => "palette",
                                            "brushes" => "paintbrush",
                                            "plugin" => "puzzle",
                                            _ => "boxes",
                                        };
                                        if let Some(icon) = crate::icons::glyph(shape) {
                                            ui.add(egui::Image::new(icon).fit_to_exact_size(egui::Vec2::splat(20.0)).tint(t.accent_ink));
                                        }
                                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                            ui.add_space(22.0);
                                            ui.label(
                                                egui::RichText::new(format!("{:.1}", item.details.rating_average.unwrap_or_default()))
                                                    .family(crate::theme::mono())
                                                    .color(t.ink_strong),
                                            );
                                            if let Some(star) = crate::icons::glyph("star-filled") {
                                                ui.add(egui::Image::new(star).fit_to_exact_size(egui::Vec2::splat(14.0)).tint(t.line_strong));
                                            }
                                            let mut kind = item.details.kind.clone();
                                            if let Some(first) = kind.get_mut(..1) {
                                                first.make_ascii_uppercase();
                                            }
                                            let facts: Vec<&str> = [kind.as_str(), item.details.downloads_label.as_deref().unwrap_or_default()]
                                                .into_iter()
                                                .filter(|s| !s.is_empty())
                                                .collect();
                                            ui.label(egui::RichText::new(facts.join(" · ")).color(t.muted));
                                            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                                ui.add(egui::Label::new(egui::RichText::new(&item.name).strong().color(t.ink_strong)).truncate());
                                            });
                                        });
                                    });
                                ui.painter().hline(span, row.response.rect.top(), t.hairline());
                            }
                        });
                    });
                });
            }
            if cols > 1 && browsing {
                let hosts: std::collections::BTreeSet<_> = visible
                    .iter()
                    .flat_map(|p| p.compatibility.iter().map(|c| c.host.as_str()))
                    .filter(|host| artcraft_launcher_core::SUITE.iter().any(|app| app.name.eq_ignore_ascii_case(host)))
                    .collect();
                if !hosts.is_empty() {
                    ui.add_space(22.0);
                    ui.label(egui::RichText::new(tl!("Browse by Craft app")).size(16.0).strong().color(t.ink_strong));
                    ui.add_space(8.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(16.0, 12.0);
                        let shown = hosts.len().min(8) as f32;
                        let tile = ((ui.available_width() + 16.0) / shown - 16.5).clamp(150.0, 280.0);
                        for host in hosts.iter().take(8) {
                            let app = artcraft_launcher_core::SUITE.iter().find(|app| app.name.eq_ignore_ascii_case(host));
                            let label = app.map_or(*host, |app| app.name);
                            let count = page.items.iter().filter(|p| p.compatibility.iter().any(|c| c.host == *host)).count();
                            let (rect, tile_response) = ui.allocate_exact_size(egui::vec2(tile, 64.0), egui::Sense::click());
                            tile_response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
                            let edge = if tile_response.has_focus() {
                                egui::Stroke::new(1.0, t.focus)
                            } else if tile_response.hovered() {
                                egui::Stroke::new(1.0, t.card_hover_border)
                            } else {
                                t.hairline()
                            };
                            ui.painter().rect(rect, 0.0, t.surface, edge, egui::StrokeKind::Inside);
                            let mut text_left = rect.left() + 14.0;
                            if let Some(image) = app.and_then(|app| crate::icons::app_image(ui.ctx(), app.id, true)) {
                                image.paint_at(ui, egui::Rect::from_min_size(egui::pos2(text_left, rect.center().y - 18.0), egui::Vec2::splat(36.0)));
                                text_left += 48.0;
                            }
                            let painter = ui.painter().with_clip_rect(rect.shrink(8.0));
                            painter.text(
                                egui::pos2(text_left, rect.center().y - 1.0),
                                egui::Align2::LEFT_BOTTOM,
                                label,
                                egui::FontId::new(14.0, crate::theme::semibold()),
                                t.ink_strong,
                            );
                            painter.text(
                                egui::pos2(text_left, rect.center().y + 3.0),
                                egui::Align2::LEFT_TOP,
                                fmt(tl!("{count} extensions"), &[("count", &count.to_string())]),
                                egui::FontId::proportional(12.0),
                                t.muted,
                            );
                            if tile_response.clicked() {
                                self.host = host.to_string();
                            }
                        }
                    });
                }
            }
            let (themes, projects): (Vec<_>, Vec<_>) = visible
                .into_iter()
                .filter(|item| !spotlight.is_some_and(|featured| std::ptr::eq(*item, featured)))
                .partition(|item| matches!(item.details.kind.to_ascii_lowercase().as_str(), "theme" | "themes" | "preset" | "presets"));
            // One shelf alone is the whole page, so it shows every listing instead of one row.
            let single = themes.is_empty() || projects.is_empty();
            for ((heading, items), expanded) in
                [(tl!("New on craft.ing"), projects), (tl!("Themes and presets"), themes)].into_iter().zip(&mut self.expanded_shelves)
            {
                if items.is_empty() {
                    continue;
                }
                ui.add_space(22.0);
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(heading).size(16.0).strong().color(t.ink_strong));
                    if items.len() > cols && browsing && !single {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.link(if *expanded { tl!("Show less") } else { tl!("View all") }).clicked() {
                                *expanded = !*expanded;
                            }
                        });
                    }
                });
                ui.add_space(8.0);
                let count = if *expanded || !browsing || single { items.len() } else { items.len().min(cols) };
                for row in items[..count].chunks(cols) {
                    ui.columns(cols, |cells| {
                        for (cell, item) in cells.iter_mut().zip(row) {
                            Self::card(cell, item, 150.0, &t);
                        }
                    });
                    ui.add_space(16.0);
                }
            }
        });
        if let Some((publisher, slug)) = &self.detail {
            if let Some(item) = page.items.iter().find(|item| &item.path_slug == slug && &item.namespace.handle == publisher) {
                let dialog = crate::sheet::modal(egui::Id::unique("extension-details")).show(ui.ctx(), |ui| {
                    ui.set_max_width(440.0_f32.min(ui.ctx().content_rect().width() - 40.0));
                    ui.heading(&item.name);
                    ui.label(&item.summary);
                    ui.label(fmt(tl!("by {name}"), &[("name", &item.namespace.display_name)]));
                    let hosts = item.compatibility.iter().map(|host| host.host.as_str()).collect::<Vec<_>>().join(", ");
                    if !hosts.is_empty() {
                        ui.label(format!("{} · {hosts}", tl!("Works with")));
                    }
                    if let Some(version) = &item.details.version {
                        ui.label(format!("{} · {version}", tl!("Version")));
                    }
                    if let Some(size) = &item.details.size_label {
                        ui.label(size);
                    }
                    if let Some(url) = item.project_page()
                        && ui.link("craft.ing ↗").clicked()
                    {
                        widgets::open_external_link(ui.ctx(), &url);
                    }
                    if widgets::button(ui, tl!("Done"), widgets::Kind::Secondary, 80.0).clicked() {
                        ui.close();
                    }
                });
                dialog.response.clone().accessible_name(&item.name);
                if dialog.should_close() {
                    self.detail = None;
                }
            } else {
                self.detail = None;
            }
        }
        let next = page.next_offset.filter(|n| *n > self.offset);
        ui.horizontal(|ui| {
            if self.offset > 0 && ui.button(tl!("Previous")).clicked() {
                self.offset = self.offset.saturating_sub(24);
                self.page = None;
            }
            if let Some(next) = next
                && ui.button(tl!("Next")).clicked()
            {
                self.offset = next;
                self.page = None;
            }
        });
    }
}

#[cfg(test)]
mod tests;
