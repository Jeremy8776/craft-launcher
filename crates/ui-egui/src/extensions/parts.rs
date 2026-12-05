//! The drawn pieces of the Extensions page: the installed table, the featured panel and the
//! listing card. They only read a listing; the one action they offer is opening its project page.
use artcraft_launcher_core::extensions::{Listing, MARKETPLACE};
use egui::Ui;

use super::Extensions;
use crate::i18n::fmt;
use crate::theme::Tokens;
use crate::widgets;

impl Extensions {
    pub(super) fn filters(&mut self, ui: &mut Ui) {
        let t = Tokens::get(ui.ctx());
        ui.set_width(392.0);
        ui.spacing_mut().item_spacing.y = 8.0;
        let divider = |ui: &mut Ui| {
            ui.add_space(6.0);
            let (line, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), egui::Sense::hover());
            ui.painter().rect_filled(line, 0.0, t.table_divider);
            ui.add_space(6.0);
        };
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(tl!("Filters")).size(16.0).strong().color(t.ink_strong));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.link(tl!("Reset")).accessible_name(tl!("Reset filters")).clicked() {
                    self.filter.clear();
                    self.kind.clear();
                    self.host.clear();
                    self.category.clear();
                    self.publisher = None;
                }
            });
        });
        divider(ui);
        let items = self.page.as_ref().and_then(|page| page.as_ref().ok()).map_or(&[][..], |page| page.items.as_slice());
        let hosts: std::collections::BTreeSet<_> = items.iter().flat_map(|item| item.compatibility.iter().map(|c| c.host.as_str())).collect();
        let categories: std::collections::BTreeSet<_> =
            items.iter().filter_map(|item| item.details.category.as_deref()).filter(|s| !s.is_empty()).collect();
        let app_icon = |ctx: &egui::Context, host: &str| {
            artcraft_launcher_core::SUITE
                .iter()
                .find(|app| app.name.eq_ignore_ascii_case(host))
                .and_then(|app| crate::icons::app_image(ctx, app.id, true))
                .map(|image| image.fit_to_exact_size(egui::Vec2::splat(20.0)))
        };
        let publisher = [
            (None, widgets::Cell { label: tl!("All"), tip: tl!("All"), count: None }),
            (Some(true), widgets::Cell { label: tl!("Official"), tip: tl!("Official"), count: None }),
            (Some(false), widgets::Cell { label: tl!("Community"), tip: tl!("Community"), count: None }),
        ];
        for (label, choices, value, apps) in
            [(tl!("Works with app"), hosts, &mut self.host, true), (tl!("Category"), categories, &mut self.category, false)]
        {
            if !choices.is_empty() {
                let heading = ui.label(label);
                let shown = if value.is_empty() { tl!("All").to_owned() } else { value.clone() };
                let combo = egui::ComboBox::from_id_salt(label).width(ui.available_width());
                let combo = match app_icon(ui.ctx(), value).filter(|_| apps) {
                    Some(icon) => combo.selected_text((icon, shown)),
                    None => combo.selected_text(shown),
                };
                widgets::filter_dropdown(ui, combo, |ui| {
                    let mut response = ui.selectable_value(value, String::new(), tl!("All"));
                    for name in choices {
                        response |= ui.selectable_value(value, name.to_owned(), name);
                    }
                    response
                })
                .response
                .labelled_by(heading.id);
                ui.add_space(4.0);
            }
            // The design's order: the app, then the publisher, then the category.
            if apps {
                ui.label(tl!("Publisher (craft.ing)"));
                let third = egui::vec2((ui.available_width() / 3.0).floor(), crate::theme::CONTROL_H);
                ui.horizontal(|ui| widgets::cells_with_focus(ui, &mut self.publisher, &publisher, 0.0, false, &[third; 3]));
                ui.add_space(4.0);
            }
        }
        divider(ui);
        ui.horizontal(|ui| {
            // The page stores how many listings pass the filters when it draws them.
            if let Some(count) = ui.data(|d| d.get_temp::<usize>(egui::Id::unique("extensions-matching"))) {
                ui.label(egui::RichText::new(fmt(tl!("{count} matching on craft.ing"), &[("count", &count.to_string())])).color(t.muted));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if widgets::button(ui, tl!("Done"), widgets::Kind::Primary, 96.0).clicked() {
                    ui.close();
                }
            });
        });
    }

    pub(super) fn listing_table(ui: &mut Ui, listings: &[&Listing], t: &Tokens, detail: &mut Option<(String, String)>) {
        use egui_extras::{Column, TableBuilder};

        let width = ui.available_width();
        let row_spacing = ui.spacing().item_spacing;
        egui::Frame::new().fill(t.surface).stroke(t.hairline()).inner_margin(egui::Margin::symmetric(23, 0)).show(ui, |ui| {
            ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
            let left = ui.cursor().left();
            let top = ui.cursor().top();
            let head = egui::Rect::from_min_size(egui::pos2(left - 23.0, top), egui::vec2(width - 2.0, 36.0));
            ui.painter().rect_filled(head, 0.0, t.context_surface);
            let inner = ui.available_width();
            TableBuilder::new(ui)
                .vscroll(false)
                .striped(false)
                .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                .column(Column::exact(inner * 0.317).clip(true))
                .column(Column::exact(inner * 0.19).clip(true))
                .column(Column::remainder())
                .column(Column::exact(inner * 0.15))
                .header(36.0, |mut row| {
                    for label in [tl!("Extensions"), tl!("Works with"), tl!("Version"), tl!("Actions")] {
                        row.col(|ui| {
                            widgets::hud(ui, label, t.table_heading());
                        });
                    }
                })
                .body(|mut body| {
                    for item in listings {
                        body.row(80.0, |mut row| {
                            row.col(|ui| {
                                ui.spacing_mut().item_spacing = row_spacing;
                                let glyph = match item.details.kind.to_ascii_lowercase().as_str() {
                                    "theme" => "palette",
                                    "brushes" => "paintbrush",
                                    "plugin" => "puzzle",
                                    _ => "boxes",
                                };
                                if let Some(icon) = crate::icons::glyph(glyph) {
                                    ui.add(egui::Image::new(icon).fit_to_exact_size(egui::Vec2::splat(44.0)).tint(t.accent_ink));
                                }
                                ui.vertical(|ui| {
                                    ui.add(egui::Label::new(egui::RichText::new(&item.name).strong()).truncate());
                                    ui.add(egui::Label::new(egui::RichText::new(&item.summary).small().color(t.muted)).truncate())
                                        .on_hover_text(&item.summary);
                                });
                            });
                            row.col(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                for host in &item.compatibility {
                                    let app = artcraft_launcher_core::SUITE.iter().find(|app| app.name.eq_ignore_ascii_case(&host.host));
                                    if let Some(image) = app.and_then(|app| crate::icons::app_image(ui.ctx(), app.id, true)) {
                                        ui.add(image.fit_to_exact_size(egui::Vec2::splat(22.0)).alt_text(&host.host)).on_hover_text(&host.host);
                                    } else {
                                        ui.small(&host.host);
                                    }
                                }
                            });
                            row.col(|ui| {
                                ui.vertical(|ui| {
                                    if let Some(version) = &item.details.version {
                                        ui.label(version);
                                    }
                                    if let Some(size) = &item.details.size_label {
                                        ui.small(size);
                                    }
                                    if let Some(rating) = item.details.rating_average {
                                        ui.small(format!("{rating:.1} / 5"));
                                    }
                                });
                            });
                            row.col(|ui| {
                                if widgets::button(ui, tl!("View details"), widgets::Kind::Secondary, 100.0)
                                    .accessible_name(format!("{} · {}", tl!("View details"), item.name))
                                    .clicked()
                                {
                                    *detail = Some((item.namespace.handle.clone(), item.path_slug.clone()));
                                }
                            });
                        });
                    }
                });
            for index in 1..listings.len() {
                let y = top + 36.0 + index as f32 * 80.0;
                ui.painter().rect_filled(egui::Rect::from_min_size(egui::pos2(left, y), egui::vec2(inner, 1.0)), 0.0, t.table_divider);
            }
            let (footer, _) = ui.allocate_exact_size(egui::vec2(inner, 54.0), egui::Sense::hover());
            let background = footer.expand2(egui::vec2(23.0, 0.0));
            ui.painter().rect_filled(background, 0.0, t.context_surface);
            ui.painter().hline(background.x_range(), footer.top(), t.hairline());
            ui.scope_builder(egui::UiBuilder::new().max_rect(footer).layout(egui::Layout::left_to_right(egui::Align::Center)), |ui| {
                ui.small(tl!("Catalog source"));
                ui.add_space(8.0);
                if ui.link("craft.ing ↗").clicked() {
                    widgets::open_external_link(ui.ctx(), MARKETPLACE);
                }
            });
        });
    }
    pub(super) fn spotlight(ui: &mut Ui, item: &Listing, t: &Tokens, detail: &mut Option<(String, String)>) {
        let frame = egui::Frame::new().fill(t.surface).stroke(t.hairline()).inner_margin(egui::Margin::symmetric(28, 22)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_min_height(206.0);
            let lead = if item.details.featured { tl!("Featured") } else { tl!("Top rated") };
            let eyebrow = if item.details.kind.is_empty() { lead.to_owned() } else { format!("{lead} · {}", item.details.kind) };
            widgets::hud(ui, &eyebrow, t.accent_ink);
            ui.add_space(8.0);
            ui.label(egui::RichText::new(&item.name).size(24.0).strong().color(t.ink_strong));
            ui.add_space(4.0);
            ui.label(egui::RichText::new(&item.summary).color(t.muted));
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let mut facts = Vec::new();
                if let Some(rating) = item.details.rating_average {
                    if let Some(star) = crate::icons::glyph("star-filled") {
                        ui.add(egui::Image::new(star).fit_to_exact_size(egui::Vec2::splat(14.0)).tint(t.line_strong));
                    }
                    ui.label(format!("{rating:.1} ({})", item.details.review_count));
                    facts.push(String::new());
                }
                if let (Some(count), Some(size)) = (&item.details.downloads_label, &item.details.size_label) {
                    facts.push(fmt(tl!("{count} downloads · {size}"), &[("count", count), ("size", size)]));
                }
                let publisher = if item.details.official { tl!("ArtCraft") } else { tl!("Community") };
                facts.push(format!("{} ({publisher})", fmt(tl!("By {name}"), &[("name", &item.namespace.display_name)])));
                ui.label(egui::RichText::new(facts.join(" · ").trim_start()).color(t.muted));
            });
            ui.add_space(12.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                for host in &item.compatibility {
                    if let Some(app) = artcraft_launcher_core::SUITE.iter().find(|app| app.name.eq_ignore_ascii_case(&host.host))
                        && let Some(icon) = crate::icons::app_image(ui.ctx(), app.id, true)
                    {
                        ui.add(icon.fit_to_exact_size(egui::Vec2::splat(32.0)).alt_text(&host.host)).on_hover_text(&host.host);
                    } else {
                        ui.small(&host.host);
                    }
                }
                if let Some(url) = item.project_page()
                    && widgets::labelled_button(ui, "craft.ing ↗", &format!("craft.ing ↗ · {}", item.name), widgets::Kind::Primary, 120.0).clicked()
                {
                    widgets::open_external_link(ui.ctx(), &url);
                }
                if widgets::button(ui, tl!("View details"), widgets::Kind::Secondary, 120.0).clicked() {
                    *detail = Some((item.namespace.handle.clone(), item.path_slug.clone()));
                }
            });
        });
        let rect = frame.response.rect;
        ui.painter().rect_filled(rect.with_max_x(rect.left() + 4.0), 0.0, t.accent);
    }

    pub(super) fn card(ui: &mut Ui, item: &artcraft_launcher_core::extensions::Listing, height: f32, t: &Tokens) {
        egui::Frame::new().fill(t.surface).stroke(t.hairline()).inner_margin(20).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_min_height(height);
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 18.0;
                let (tile, _) = ui.allocate_exact_size(egui::Vec2::splat(72.0), egui::Sense::hover());
                ui.painter().rect_filled(tile, 0.0, t.context_surface);
                let shape = match item.details.kind.to_lowercase().as_str() {
                    "theme" => "palette",
                    "brushes" => "paintbrush",
                    "plugin" => "puzzle",
                    _ => "boxes",
                };
                if let Some(icon) = crate::icons::glyph(shape) {
                    egui::Image::new(icon).tint(t.accent_ink).paint_at(ui, egui::Rect::from_center_size(tile.center(), egui::Vec2::splat(34.0)));
                }
                ui.vertical(|ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.x = 8.0;
                    ui.horizontal(|ui| {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let mut kind = item.details.kind.clone();
                            if let Some(first) = kind.get_mut(..1) {
                                first.make_ascii_uppercase();
                            }
                            ui.label(egui::RichText::new(kind).color(t.muted));
                            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                ui.add(egui::Label::new(egui::RichText::new(&item.name).size(17.0).strong().color(t.ink_strong)).truncate());
                            });
                        });
                    });
                    ui.add(egui::Label::new(&item.summary).truncate()).on_hover_text(&item.summary);
                    ui.horizontal(|ui| {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if let Some(rating) = item.details.rating_average {
                                ui.label(format!("{rating:.1} ({})", item.details.review_count));
                                if let Some(star) = crate::icons::glyph("star-filled") {
                                    ui.add(egui::Image::new(star).fit_to_exact_size(egui::Vec2::splat(14.0)).tint(t.line_strong));
                                }
                            }
                            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                let publisher = if item.details.official { tl!("ArtCraft") } else { tl!("Community") };
                                let by = format!("{} · {publisher}", fmt(tl!("By {name}"), &[("name", &item.namespace.display_name)]));
                                ui.add(egui::Label::new(egui::RichText::new(by).small().color(t.muted)).truncate());
                            });
                        });
                    });
                });
            });
            ui.add_space(10.0);
            let (line, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), egui::Sense::hover());
            ui.painter().rect_filled(line, 0.0, t.table_divider);
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.set_min_height(if item.compatibility.is_empty() && item.details.downloads_label.is_none() { 34.0 } else { 52.0 });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Max), |ui| {
                    if let Some(url) = item.project_page()
                        && widgets::labelled_button(ui, "craft.ing ↗", &format!("craft.ing ↗ · {}", item.name), widgets::Kind::Secondary, 120.0)
                            .clicked()
                    {
                        widgets::open_external_link(ui.ctx(), &url);
                    }
                    ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            if !item.compatibility.is_empty() {
                                ui.label(egui::RichText::new(tl!("Works with")).small().color(t.muted));
                            }
                            for host in &item.compatibility {
                                if let Some(app) = artcraft_launcher_core::SUITE.iter().find(|app| app.name.eq_ignore_ascii_case(&host.host))
                                    && let Some(icon) = crate::icons::app_image(ui.ctx(), app.id, true)
                                {
                                    ui.add(icon.fit_to_exact_size(egui::Vec2::splat(24.0)).alt_text(&host.host)).on_hover_text(&host.host);
                                } else {
                                    ui.small(&host.host);
                                }
                            }
                        });
                        if let (Some(count), Some(size)) = (&item.details.downloads_label, &item.details.size_label) {
                            ui.label(
                                egui::RichText::new(fmt(tl!("{count} downloads · {size}"), &[("count", count), ("size", size)]))
                                    .small()
                                    .color(t.muted),
                            );
                        }
                    });
                });
            });
        });
    }
    pub(super) fn project_link(ui: &mut Ui, item: &artcraft_launcher_core::extensions::Listing) {
        if let Some(url) = item.project_page()
            && ui.link("craft.ing ↗").accessible_name(format!("craft.ing ↗ · {}", item.name)).clicked()
        {
            widgets::open_external_link(ui.ctx(), &url);
        }
    }
}
