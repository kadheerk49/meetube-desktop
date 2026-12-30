//! "Save to playlist": the account's playlists with a tick at those that have it, and a new one.

use super::*;
use crate::playlists::Own;

pub(super) struct SaveTo {
    ids: Vec<String>,
    lists: Option<Result<Vec<Own>, String>>,
    /// What a new one is to be called.
    name: String,
}

impl App {
    /// Asks where `ids` go; `name`: what a new playlist would be called.
    pub(super) fn save_to(&mut self, ids: Vec<String>, name: &str) {
        if !self.signed_in() {
            return self.sign_in();
        }
        if ids.is_empty() {
            return;
        }
        self.save_to = Some(SaveTo { ids: ids.clone(), lists: None, name: name.to_owned() });
        let yt = self.yt.clone();
        self.spawn(async move {
            let lists = yt.own_playlists(&ids).await;
            Msg::Lists(ids, lists)
        });
    }

    pub(super) fn lists_got(&mut self, ids: &[String], lists: anyhow::Result<Vec<Own>>) {
        if let Some(s) = self.save_to.as_mut().filter(|s| s.ids == ids) {
            s.lists = Some(lists.map_err(|e| format!("{e:#}")));
        }
    }

    pub(super) fn save_box(&mut self, ctx: &egui::Context) {
        let Some(s) = &mut self.save_to else { return };
        let g = glass::of(ctx.global_style().visuals.dark_mode);
        let (mut put, mut make, mut close) = (None, false, false);
        let r = egui::Modal::new(egui::Id::unique("save to")).frame(egui::Frame::popup(&ctx.global_style()).inner_margin(24)).show(ctx, |ui| {
            ui.set_width(360.0);
            ui.label(RichText::new(tr("Save to playlist")).font(glass::bold(18.0)));
            ui.add_space(12.0);
            match &mut s.lists {
                None => drop(ui.vertical_centered(|ui| crate::loader::show(ui, 40.0))),
                Some(Err(e)) => drop(ui.label(tr(e))),
                Some(Ok(lists)) => {
                    egui::ScrollArea::vertical().max_height(300.0).auto_shrink([false, true]).show(ui, |ui| {
                        for l in lists {
                            let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::click());
                            let resp = named(resp, &l.title);
                            g.state(ui.painter(), rect, 10.0, g.text, &resp);
                            let title = watch::one_line(ui, &l.title, FontId::proportional(15.0), g.text, rect.width() - 60.0);
                            ui.painter().galley(pos2(rect.left() + 12.0, rect.center().y - title.size().y / 2.0), title, g.text);
                            let dot = pos2(rect.right() - 24.0, rect.center().y);
                            if l.has {
                                ui.painter().circle_filled(dot, 11.0, g.accent);
                                paint_icon(ui, icon::CHECK, dot, 16.0, INK);
                            } else {
                                ui.painter().circle_stroke(dot, 10.0, egui::Stroke::new(1.5, g.weak));
                            }
                            if resp.clicked() {
                                l.has = !l.has;
                                put = Some((l.id.clone(), l.has));
                            }
                        }
                    });
                }
            }
            ui.add_space(12.0);
            ui.label(RichText::new(tr("New playlist")).color(g.weak).size(13.0));
            let field = ui.add(egui::TextEdit::singleline(&mut s.name).desired_width(f32::INFINITY).margin(vec2(12.0, 10.0)).hint_text(tr("Title")));
            make = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            ui.add_space(12.0);
            ui.allocate_ui_with_layout(vec2(ui.available_width(), 44.0), Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                close = g.tonal(ui, None, "Done").clicked();
                make |= g.tonal(ui, None, "Create").clicked();
            });
        });
        make &= !s.name.trim().is_empty();
        let (ids, name) = (s.ids.clone(), s.name.clone());
        let yt = self.yt.clone();
        if let Some((list, on)) = put {
            self.spawn(async move { Msg::Changed(String::new(), yt.put(&list, &ids, on).await) });
        } else if make {
            self.say(trf!("Saved to {}", name.trim()));
            self.spawn(async move { Msg::Changed(String::new(), yt.create_playlist(&name, &ids).await) });
        }
        if make || close || r.should_close() {
            self.save_to = None;
        }
    }
}
