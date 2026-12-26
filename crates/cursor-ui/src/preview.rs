use cursor_core::format::{self, Bitmap, Frame};
use eframe::egui::{self, Color32, Pos2, Rect, TextureHandle, TextureOptions};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub struct Anim {
    frames: Vec<(TextureHandle, u32)>,
    total_ms: u32,

    hot: egui::Vec2,
}

impl Anim {
    pub fn from_frames(ctx: &egui::Context, name: &str, source: &[Frame], filter: TextureOptions) -> Self {
        let frames: Vec<_> = source
            .iter()
            .enumerate()
            .map(|(i, f)| {
                (
                    texture(ctx, &format!("{name}#{i}"), &f.bitmap, filter),
                    f.delay_ms.max(16),
                )
            })
            .collect();
        let total_ms = frames.iter().map(|f| f.1).sum();
        let hot = source_hotspot(source);
        Self { frames, total_ms, hot }
    }

    pub fn size(&self) -> egui::Vec2 {
        self.frames.first().map_or(egui::Vec2::ZERO, |f| f.0.size_vec2())
    }

    pub fn follow_pointer(&self, ctx: &egui::Context, size: u32) {
        let Some(pos) = ctx.pointer_latest_pos() else { return };
        let side = if size == 0 { 48.0 } else { size as f32 } / ctx.pixels_per_point();
        let rect = Rect::from_min_size(pos - self.hot * side, egui::Vec2::splat(side));
        let layer = egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("try-cursor"));
        self.paint_with(&ctx.layer_painter(layer), ctx, rect);
        ctx.set_cursor_icon(egui::CursorIcon::None);
        ctx.request_repaint();
    }

    pub fn paint(&self, ui: &egui::Ui, rect: Rect) {
        self.paint_with(ui.painter(), ui.ctx(), rect);
    }

    fn paint_with(&self, painter: &egui::Painter, ctx: &egui::Context, rect: Rect) {
        let Some(first) = self.frames.first() else { return };
        let mut frame = first;
        if self.frames.len() > 1 && self.total_ms > 0 {
            let mut t = ((ctx.input(|i| i.time) * 1000.0) as u64 % u64::from(self.total_ms)) as u32;
            for f in &self.frames {
                frame = f;
                if t < f.1 {
                    ctx.request_repaint_after(Duration::from_millis(u64::from(f.1 - t)));
                    break;
                }
                t -= f.1;
            }
        }
        let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
        painter.image(frame.0.id(), rect, uv, Color32::WHITE);
    }
}

fn source_hotspot(frames: &[Frame]) -> egui::Vec2 {
    frames.first().map_or(egui::Vec2::ZERO, |f| {
        let b = &f.bitmap;
        egui::vec2(
            b.hot_x as f32 / b.width.max(1) as f32,
            b.hot_y as f32 / b.height.max(1) as f32,
        )
    })
}

pub fn texture(ctx: &egui::Context, name: &str, b: &Bitmap, filter: TextureOptions) -> TextureHandle {
    let image = egui::ColorImage::from_rgba_unmultiplied([b.width as usize, b.height as usize], &b.rgba);
    ctx.load_texture(name, image, filter)
}

#[derive(Default)]
pub struct Cache(HashMap<PathBuf, Option<Anim>>);

impl Cache {
    pub fn clear(&mut self) {
        self.0.clear();
    }

    pub fn paint(&mut self, ui: &egui::Ui, path: &Path, rect: Rect) {
        if !ui.is_rect_visible(rect) {
            return;
        }
        match self.load(ui.ctx(), path) {
            Some(a) => a.paint(ui, rect),
            None => {
                ui.painter().text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    "?",
                    egui::FontId::proportional(20.0),
                    Color32::GRAY,
                );
            }
        }
    }

    pub fn follow_pointer(&mut self, ui: &egui::Ui, path: &Path, size: u32) {
        let ctx = ui.ctx();
        if let Some(anim) = self.load(ctx, path) {
            anim.follow_pointer(ctx, size);
        }
    }

    fn load(&mut self, ctx: &egui::Context, path: &Path) -> Option<&Anim> {
        if self.0.len() > 160 && !self.0.contains_key(path) {
            self.0.clear();
        }
        self.0
            .entry(path.to_path_buf())
            .or_insert_with(|| {
                let data = format::read_limited(path, format::MAX_FILE_BYTES).ok()?;
                let frames = format::load_frames(&data, 64).ok()?;
                let name = path.to_string_lossy();
                Some(Anim::from_frames(ctx, &name, &frames, TextureOptions::LINEAR))
            })
            .as_ref()
    }
}
