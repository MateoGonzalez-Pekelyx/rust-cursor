use crate::theme;
use eframe::egui::{self, Align2, Color32, FontId, Mesh, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind, Vec2};

#[derive(Clone, Copy)]
pub enum Icon {
    Library,
    Explore,
    Import,
    Create,
    Settings,
    Folder,
    Star,
    Plus,
}

pub fn star(painter: &egui::Painter, center: Pos2, r: f32, filled: bool, color: Color32) {
    let points: Vec<Pos2> = (0..10)
        .map(|i| {
            let a = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0;
            let radius = if i % 2 == 0 { r } else { r * 0.45 };
            center + Vec2::new(a.cos(), a.sin()) * radius
        })
        .collect();
    if filled {
        let mut mesh = Mesh::default();
        mesh.colored_vertex(center, color);
        points.iter().for_each(|p| mesh.colored_vertex(*p, color));
        for i in 0..10 {
            mesh.add_triangle(0, 1 + i, 1 + (i + 1) % 10);
        }
        painter.add(mesh);
    }
    painter.add(Shape::closed_line(points, Stroke::new(1.3_f32, color)));
}

pub fn icon(painter: &egui::Painter, center: Pos2, kind: Icon, color: Color32) {
    let s = Stroke::new(1.6_f32, color);
    let at = |x: f32, y: f32| center + Vec2::new(x, y);
    let line = |a: Pos2, b: Pos2| {
        painter.line_segment([a, b], s);
    };
    let rect = |a: Pos2, b: Pos2, r: f32| {
        painter.rect_stroke(Rect::from_min_max(a, b), r, s, StrokeKind::Middle);
    };
    match kind {
        Icon::Library => {
            for (x, y) in [(-8.0, -8.0), (1.0, -8.0), (-8.0, 1.0), (1.0, 1.0)] {
                rect(at(x, y), at(x + 7.0, y + 7.0), 2.0);
            }
        }
        Icon::Explore => {
            rect(at(-7.5, -7.5), at(4.5, 4.5), 0.0);
            line(at(3.0, 3.0), at(8.0, 8.0));
        }
        Icon::Import => {
            line(at(0.0, -8.0), at(0.0, 3.0));
            line(at(-4.5, -1.5), at(0.0, 3.0));
            line(at(4.5, -1.5), at(0.0, 3.0));
            line(at(-8.0, 3.0), at(-8.0, 8.0));
            line(at(-8.0, 8.0), at(8.0, 8.0));
            line(at(8.0, 8.0), at(8.0, 3.0));
        }
        Icon::Create => {
            rect(at(-8.0, -8.0), at(8.0, 8.0), 4.0);
            line(at(-4.0, 0.0), at(4.0, 0.0));
            line(at(0.0, -4.0), at(0.0, 4.0));
        }
        Icon::Settings => {
            for (y, x) in [(-5.0, 3.0), (0.0, -3.0), (5.0, 1.0)] {
                line(at(-8.0, y), at(8.0, y));
                painter.rect(
                    Rect::from_center_size(at(x, y), Vec2::splat(5.0)),
                    0.0,
                    theme::SIDEBAR,
                    s,
                    StrokeKind::Middle,
                );
            }
        }
        Icon::Folder => {
            painter.add(Shape::closed_line(
                vec![
                    at(-8.0, -6.0),
                    at(-2.0, -6.0),
                    at(0.0, -3.5),
                    at(8.0, -3.5),
                    at(8.0, 6.5),
                    at(-8.0, 6.5),
                ],
                s,
            ));
        }
        Icon::Star => star(painter, center, 8.5, false, color),
        Icon::Plus => {
            line(at(-5.0, 0.0), at(5.0, 0.0));
            line(at(0.0, -5.0), at(0.0, 5.0));
        }
    }
}

pub fn nav(ui: &mut egui::Ui, kind: Icon, label: &str, active: bool, count: Option<usize>) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 34.0), Sense::click());
    let painter = ui.painter();
    if active {
        painter.rect_filled(rect, 0.0, theme::ACCENT.gamma_multiply(0.22));
        let bar = Rect::from_min_size(rect.left_top() + Vec2::new(0.0, 9.0), Vec2::new(3.0, 16.0));
        painter.rect_filled(bar, 0.0, theme::ACCENT);
    } else if response.hovered() {
        painter.rect_filled(rect, 0.0, theme::CARD);
    }
    let color = if active || response.hovered() {
        theme::TEXT
    } else {
        theme::TEXT_DIM
    };
    icon(painter, rect.left_center() + Vec2::new(22.0, 0.0), kind, color);
    let mut job = egui::text::LayoutJob::simple_singleline(label.to_string(), FontId::proportional(14.0), color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(rect.width() - 76.0);
    let galley = painter.layout_job(job);
    let pos = Pos2::new(rect.left() + 42.0, rect.center().y - galley.size().y / 2.0);
    painter.galley(pos, galley, color);
    if let Some(n) = count {
        let pos = rect.right_center() - Vec2::new(10.0, 0.0);
        painter.text(
            pos,
            Align2::RIGHT_CENTER,
            n,
            FontId::proportional(12.0),
            theme::TEXT_DIM,
        );
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn centered(painter: &egui::Painter, center: Pos2, width: f32, text: &str, font: FontId, color: Color32) {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_string(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(width);
    let galley = painter.layout_job(job);
    painter.galley(center - galley.size() / 2.0, galley, color);
}

pub fn title(painter: &egui::Painter, center: Pos2, width: f32, text: &str, font: FontId, color: Color32) {
    let mut job = egui::text::LayoutJob::simple(text.to_string(), font, color, width);
    job.wrap.max_rows = 2;
    job.halign = egui::Align::Center;
    let galley = painter.layout_job(job);
    painter.galley(Pos2::new(center.x, center.y - galley.size().y / 2.0), galley, color);
}

pub fn toggle(ui: &mut egui::Ui, on: &mut bool, label: &str, help: &str) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        let (rect, response) = ui.allocate_exact_size(Vec2::new(42.0, 22.0), Sense::click());
        if response.clicked() {
            *on = !*on;
            changed = true;
        }
        let t = ui.ctx().animate_bool(response.id, *on);
        let fill = if *on { theme::ACCENT } else { theme::TILE };
        ui.painter().rect_filled(rect, 0.0, fill);
        let x = egui::lerp(rect.left() + 11.0..=rect.right() - 11.0, t);
        let knob = Rect::from_center_size(Pos2::new(x, rect.center().y), Vec2::splat(14.0));
        ui.painter().rect_filled(knob, 0.0, Color32::WHITE);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            ui.label(label);
            ui.small(egui::RichText::new(help).color(theme::TEXT_DIM));
        });
    });
    changed
}
