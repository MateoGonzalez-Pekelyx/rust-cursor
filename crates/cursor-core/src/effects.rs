//! Efectos que se dibujan alrededor del puntero. El mismo simulador sirve para la
//! vista previa de la interfaz y para la capa transparente del daemon.
use serde::{Deserialize, Serialize};

pub const MAX_EFFECTS: usize = 8;
const MAX_PARTICLES: usize = 400;
const MAX_TRAIL: usize = 96;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    Ring,
    Sparks,
    Trail,
    Glow,
}

impl Kind {
    pub const ALL: [Kind; 4] = [Kind::Ring, Kind::Sparks, Kind::Trail, Kind::Glow];

    pub const fn label(self) -> &'static str {
        match self {
            Kind::Ring => "Onda",
            Kind::Sparks => "Chispas",
            Kind::Trail => "Estela",
            Kind::Glow => "Brillo",
        }
    }

    pub const fn uses_trigger(self) -> bool {
        matches!(self, Kind::Ring | Kind::Sparks)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Trigger {
    Press,
    Release,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Effect {
    pub kind: Kind,
    pub trigger: Trigger,
    pub color: [u8; 3],
    /// Radio en píxeles.
    pub size: u32,
    pub duration_ms: u32,
    /// De 1 a 10: cantidad de chispas, grosor u opacidad.
    pub intensity: u32,
}

impl Default for Effect {
    fn default() -> Self {
        Self::new(Kind::Ring)
    }
}

impl Effect {
    pub fn new(kind: Kind) -> Self {
        let (color, size, duration_ms) = match kind {
            Kind::Ring => ([0, 200, 255], 36, 400),
            Kind::Sparks => ([255, 200, 40], 50, 500),
            Kind::Trail => ([200, 80, 255], 7, 350),
            Kind::Glow => ([255, 120, 60], 30, 400),
        };
        Self {
            kind,
            trigger: Trigger::Press,
            color,
            size,
            duration_ms,
            intensity: 5,
        }
    }

    fn clamped(mut self) -> Self {
        self.size = self.size.clamp(2, 150);
        self.duration_ms = self.duration_ms.clamp(80, 3000);
        self.intensity = self.intensity.clamp(1, 10);
        self
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Form {
    /// Borde de círculo del grosor indicado.
    Ring(u32),
    Dot,
    /// Círculo que se desvanece hacia el borde.
    Soft,
    /// Línea continua que se afina: puntos con su radio y opacidad.
    Stroke(Vec<Node>),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Node {
    pub x: f32,
    pub y: f32,
    pub r: f32,
    pub alpha: f32,
}

#[derive(Debug, Clone)]
pub struct Shape {
    pub x: f32,
    pub y: f32,
    pub r: f32,
    pub form: Form,
    pub color: [u8; 3],
    pub alpha: f32,
}

struct Particle {
    effect: usize,
    born: u64,
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
}

#[derive(Default)]
pub struct Sim {
    effects: Vec<Effect>,
    particles: Vec<Particle>,
    pointer: Option<(f32, f32)>,
    /// Recorrido reciente del puntero, del más viejo al más nuevo.
    path: Vec<(f32, f32, u64)>,
    seed: u32,
}

impl Sim {
    pub fn new(effects: &[Effect]) -> Self {
        Self {
            effects: effects.iter().take(MAX_EFFECTS).map(|e| e.clamped()).collect(),
            particles: Vec::new(),
            pointer: None,
            path: Vec::new(),
            seed: 0x9e37_79b9,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.effects.is_empty()
    }

    fn random(&mut self) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        (self.seed % 10_000) as f32 / 10_000.0
    }

    fn push(&mut self, particle: Particle) {
        if self.particles.len() >= MAX_PARTICLES {
            self.particles.remove(0);
        }
        self.particles.push(particle);
    }

    pub fn click(&mut self, trigger: Trigger, x: f32, y: f32, now: u64) {
        for i in 0..self.effects.len() {
            let e = self.effects[i];
            if !e.kind.uses_trigger() || e.trigger != trigger {
                continue;
            }
            let count = if e.kind == Kind::Sparks { e.intensity * 3 } else { 1 };
            for n in 0..count {
                let angle = (n as f32 + self.random()) / count as f32 * std::f32::consts::TAU;
                let speed = if e.kind == Kind::Sparks {
                    e.size as f32 * (0.5 + self.random() * 0.5)
                } else {
                    0.0
                };
                let (vx, vy) = (angle.cos() * speed, angle.sin() * speed);
                self.push(Particle {
                    effect: i,
                    born: now,
                    x,
                    y,
                    vx,
                    vy,
                });
            }
        }
    }

    /// Posición actual del puntero; `None` si está oculto.
    pub fn pointer(&mut self, at: Option<(f32, f32)>, now: u64) {
        let previous = std::mem::replace(&mut self.pointer, at);
        if at.is_none() {
            self.path.clear();
        }
        let (Some((x0, y0)), Some((x, y))) = (previous, at) else {
            return;
        };
        if (x - x0).abs() + (y - y0).abs() < 1.0 || !self.effects.iter().any(|e| e.kind == Kind::Trail) {
            return;
        }
        if self.path.is_empty() {
            self.path.push((x0, y0, now));
        }
        self.path.push((x, y, now));
        if self.path.len() > MAX_TRAIL {
            self.path.remove(0);
        }
    }

    /// `true` mientras quede algo moviéndose.
    pub fn animating(&self) -> bool {
        !self.particles.is_empty() || !self.path.is_empty()
    }

    pub fn has_glow(&self) -> bool {
        self.effects.iter().any(|e| e.kind == Kind::Glow)
    }

    pub fn shapes(&mut self, now: u64) -> Vec<Shape> {
        let effects = &self.effects;
        self.particles
            .retain(|p| now.saturating_sub(p.born) < u64::from(effects[p.effect].duration_ms));
        let longest = effects
            .iter()
            .filter(|e| e.kind == Kind::Trail)
            .map(|e| u64::from(e.duration_ms))
            .max()
            .unwrap_or(0);
        self.path.retain(|p| now.saturating_sub(p.2) < longest);
        let mut out = Vec::new();
        for e in effects.iter().filter(|e| e.kind == Kind::Trail) {
            out.extend(trail(e, &self.path, now));
        }
        if let Some((x, y)) = self.pointer {
            for e in effects.iter().filter(|e| e.kind == Kind::Glow) {
                out.push(Shape {
                    x,
                    y,
                    r: e.size as f32,
                    form: Form::Soft,
                    color: e.color,
                    alpha: 0.15 + e.intensity as f32 * 0.075,
                });
            }
        }
        for p in &self.particles {
            let e = effects[p.effect];
            let t = now.saturating_sub(p.born) as f32 / e.duration_ms as f32;
            let fade = 1.0 - t;
            let ease = 1.0 - fade * fade;
            let size = e.size as f32;
            let (r, form, alpha) = match e.kind {
                Kind::Ring => ((size * ease).max(2.0), Form::Ring(1 + e.intensity / 2), fade),
                Kind::Sparks => ((2.0 + size / 20.0) * fade + 1.0, Form::Dot, fade),
                Kind::Trail | Kind::Glow => continue,
            };
            out.push(Shape {
                x: p.x + p.vx * ease,
                y: p.y + p.vy * ease,
                r,
                form,
                color: e.color,
                alpha: alpha.clamp(0.0, 1.0),
            });
        }
        out
    }
}

/// Suaviza el recorrido (Catmull-Rom) y lo afina hacia la cola.
fn trail(e: &Effect, path: &[(f32, f32, u64)], now: u64) -> Option<Shape> {
    const STEPS: u32 = 6;
    let duration = f32::from(u16::try_from(e.duration_ms).unwrap_or(u16::MAX));
    let node = |x: f32, y: f32, age: f32| {
        let fade = (1.0 - age / duration).clamp(0.0, 1.0);
        Node {
            x,
            y,
            r: e.size as f32 * 0.6 * fade + 0.3,
            alpha: (fade * (0.3 + e.intensity as f32 * 0.07)).min(1.0),
        }
    };
    let at = |i: usize| path[i.min(path.len() - 1)];
    let mut nodes = Vec::new();
    for i in 0..path.len().saturating_sub(1) {
        let (p0, p1, p2, p3) = (at(i.saturating_sub(1)), at(i), at(i + 1), at(i + 2));
        let (age1, age2) = (now.saturating_sub(p1.2) as f32, now.saturating_sub(p2.2) as f32);
        for n in 0..STEPS {
            let t = n as f32 / STEPS as f32;
            let curve = |a: f32, b: f32, c: f32, d: f32| {
                0.5 * (2.0 * b
                    + (c - a) * t
                    + (2.0 * a - 5.0 * b + 4.0 * c - d) * t * t
                    + (3.0 * b - a - 3.0 * c + d) * t * t * t)
            };
            nodes.push(node(
                curve(p0.0, p1.0, p2.0, p3.0),
                curve(p0.1, p1.1, p2.1, p3.1),
                age1 + (age2 - age1) * t,
            ));
        }
    }
    let &(x, y, born) = path.last()?;
    nodes.push(node(x, y, now.saturating_sub(born) as f32));
    Some(Shape {
        x,
        y,
        r: e.size as f32,
        form: Form::Stroke(nodes),
        color: e.color,
        alpha: 1.0,
    })
}

fn blend(pixel: &mut u32, color: [u8; 3], a: f32) {
    let old = pixel.to_le_bytes();
    let src = [color[2], color[1], color[0], 255];
    let mut mixed = [0u8; 4];
    for i in 0..4 {
        mixed[i] = (f32::from(src[i]) * a + f32::from(old[i]) * (1.0 - a)).round() as u8;
    }
    *pixel = u32::from_le_bytes(mixed);
}

/// Toda la línea se compone de una vez, para que las uniones no queden marcadas.
fn rasterize_stroke(nodes: &[Node], color: [u8; 3], canvas: &mut [u32], width: usize, height: usize, ox: f32, oy: f32) {
    let span = |a: f32, b: f32, limit: usize| {
        let low = a.floor().max(0.0) as usize;
        let high = (b.ceil().max(0.0) as usize).min(limit);
        (low, high)
    };
    let mut cover = std::collections::HashMap::<usize, f32>::new();
    for pair in nodes.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let (ax, ay, bx, by) = (a.x - ox, a.y - oy, b.x - ox, b.y - oy);
        let pad = a.r.max(b.r) + 1.0;
        let (x0, x1) = span(ax.min(bx) - pad, ax.max(bx) + pad, width);
        let (y0, y1) = span(ay.min(by) - pad, ay.max(by) + pad, height);
        let (dx, dy) = (bx - ax, by - ay);
        let length = (dx * dx + dy * dy).max(0.0001);
        for y in y0..y1 {
            for x in x0..x1 {
                let (px, py) = (x as f32 + 0.5 - ax, y as f32 + 0.5 - ay);
                let t = ((px * dx + py * dy) / length).clamp(0.0, 1.0);
                let d = ((px - dx * t).powi(2) + (py - dy * t).powi(2)).sqrt();
                let r = a.r + (b.r - a.r) * t;
                let value = (r - d + 0.5).clamp(0.0, 1.0) * (a.alpha + (b.alpha - a.alpha) * t);
                if value > 0.0 {
                    let best = cover.entry(y * width + x).or_insert(0.0);
                    *best = best.max(value);
                }
            }
        }
    }
    for (index, a) in cover {
        if let Some(pixel) = canvas.get_mut(index) {
            blend(pixel, color, a);
        }
    }
}

/// Dibuja sobre un lienzo BGRA con alfa premultiplicado, con origen en `(ox, oy)`.
pub fn rasterize(shapes: &[Shape], canvas: &mut [u32], width: usize, height: usize, ox: f32, oy: f32) {
    for s in shapes {
        if let Form::Stroke(nodes) = &s.form {
            rasterize_stroke(nodes, s.color, canvas, width, height, ox, oy);
            continue;
        }
        let (cx, cy) = (s.x - ox, s.y - oy);
        let reach = s.r + 8.0;
        let x0 = (cx - reach).floor().max(0.0) as usize;
        let y0 = (cy - reach).floor().max(0.0) as usize;
        let x1 = ((cx + reach).ceil().max(0.0) as usize).min(width);
        let y1 = ((cy + reach).ceil().max(0.0) as usize).min(height);
        for y in y0..y1 {
            for x in x0..x1 {
                let d = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt();
                let cover = match &s.form {
                    Form::Dot => (s.r - d + 0.5).clamp(0.0, 1.0),
                    Form::Ring(w) => (*w as f32 / 2.0 - (d - s.r).abs() + 0.5).clamp(0.0, 1.0),
                    Form::Soft => (1.0 - d / s.r.max(1.0)).clamp(0.0, 1.0),
                    Form::Stroke(_) => 0.0,
                };
                let a = cover * s.alpha;
                if a <= 0.0 {
                    continue;
                }
                let Some(pixel) = canvas.get_mut(y * width + x) else {
                    continue;
                };
                blend(pixel, s.color, a);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn effects_live_and_die() {
        let effects: Vec<Effect> = Kind::ALL.into_iter().map(Effect::new).collect();
        let mut sim = Sim::new(&effects);
        sim.pointer(Some((50.0, 50.0)), 0);
        sim.click(Trigger::Press, 50.0, 50.0, 0);
        sim.pointer(Some((90.0, 50.0)), 10);
        assert!(sim.animating() && sim.has_glow());
        let shapes = sim.shapes(20);
        let mut canvas = vec![0u32; 200 * 200];
        rasterize(&shapes, &mut canvas, 200, 200, -50.0, -50.0);
        assert!(canvas.iter().any(|p| *p != 0));
        // Premultiplicado: ningún canal puede superar al alfa.
        assert!(canvas
            .iter()
            .all(|p| p.to_le_bytes()[..3].iter().all(|c| *c <= p.to_le_bytes()[3])));
        assert!(shapes
            .iter()
            .filter(|s| matches!(s.form, Form::Ring(_)))
            .all(|s| (s.x, s.y) == (50.0, 50.0)));
        assert_eq!(sim.shapes(10_000).len(), 1);
        assert!(!sim.animating());
    }
}
