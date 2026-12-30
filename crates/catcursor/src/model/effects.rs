//! Flat 2D effects drawn over the model frame. Fills are opaque and unantialiased because
//! the X11 shape mask is binary, so effects appear and vanish by scale, never by fading.
//! Coordinates are the 160 px canvas with the model facing right.

use serde::Deserialize;
use std::f32::consts::{PI, TAU};
use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Paint, Path, PathBuilder, Pixmap, Stroke, Transform,
};

const CANVAS: f32 = catcursor_core::CANVAS as f32;

type Point = (f32, f32);
type Rgb = [u8; 3];

const OUTLINE: Rgb = [0x16, 0x14, 0x1A];
const WHITE: Rgb = [0xFF, 0xFF, 0xFF];
const YELLOW: Rgb = [0xFF, 0xD2, 0x3F];
const GREEN: Rgb = [0x4A, 0xDE, 0x80];
const RED: Rgb = [0xFF, 0x3B, 0x30];

/// Where effects that are not tied to a projected anchor go; model specific.
#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Layout {
    pub zzz: [Point; 3],
    pub swoosh: Point,
    pub impact: Point,
    pub stars: Point,
    pub keyboard: Point,
    pub spikes: Point,
    pub ground: f32,
    pub eye_radius: f32,
}

impl Default for Layout {
    fn default() -> Self {
        Self {
            zzz: [(90.0, 54.0), (104.0, 34.0), (124.0, 12.0)],
            swoosh: (62.0, 72.0),
            impact: (122.0, 125.0),
            stars: (112.0, 100.0),
            keyboard: (80.0, 141.0),
            spikes: (80.0, 86.0),
            ground: 134.0,
            eye_radius: 8.0,
        }
    }
}

/// Projected model points, facing right.
#[derive(Clone, Copy, Debug)]
pub struct Anchors {
    pub beak: Point,
    pub eye_l: Point,
    pub eye_r: Point,
    pub head_top: Point,
}

impl Default for Anchors {
    fn default() -> Self {
        Self {
            beak: (81.0, 41.0),
            eye_l: (92.0, 50.0),
            eye_r: (70.0, 50.0),
            head_top: (80.0, 34.0),
        }
    }
}

pub struct Scene<'a> {
    pub state: &'a str,
    /// Seconds since the state started.
    pub time: f32,
    pub facing_left: bool,
    pub anchors: Anchors,
    pub layout: &'a Layout,
    /// Applied last, in output pixels, so effects stay with a shrunken model.
    pub shrink: Transform,
}

pub fn draw(pixmap: &mut Pixmap, scene: &Scene) {
    let t = scene.time;
    if !t.is_finite() || t < 0.0 {
        return;
    }
    let scale = pixmap.width() as f32 / CANVAS;
    let mut p = Painter {
        pixmap,
        scale,
        left: scene.facing_left,
        shrink: scene.shrink,
    };
    let layout = scene.layout;
    let anchors = scene.anchors;
    let ground = layout.ground;
    match scene.state {
        "sleep" => zzz(&mut p, t, &layout.zzz),
        "spin_fall" => dizzy(&mut p, t, &anchors, layout),
        "load" => thought(&mut p, t),
        "paw_left" => impact(&mut p, t, layout.impact),
        "paw_right" => swoosh(&mut p, t, layout.swoosh),
        "paw_both" => shockwave(&mut p, t, ground),
        "purr_turn" => {
            swirl(&mut p, t, ground);
            hearts(&mut p, t);
        }
        "hiss" => {
            spikes(&mut p, t, layout.spikes);
            error_tag(&mut p, t);
        }
        "confuse" => question(&mut p, t),
        "scroll_up" => chevrons(&mut p, t, -1.0),
        "scroll_down" => chevrons(&mut p, t, 1.0),
        "meow" => sound_arcs(&mut p, t, anchors.beak),
        "volume" => equaliser(&mut p, t),
        "typing" => keyboard(&mut p, t, layout.keyboard),
        "run" => {
            speed_lines(&mut p, t);
            dust(&mut p, t % 0.2, (48.0, ground - 2.0));
        }
        "roll" => {
            roll_arrow(&mut p, t);
            dust(&mut p, t - 0.3, (56.0, ground));
            dust(&mut p, t - 0.6, (104.0, ground));
        }
        "wake" => {
            surprise(&mut p, t, anchors.head_top);
            exclamation(&mut p, t);
        }
        "drag" => sweat(&mut p, t),
        _ => {}
    }
    if scene.state == "spin_fall" {
        dust(&mut p, t - 0.8, (60.0, ground + 6.0));
        dust(&mut p, t - 0.8, (110.0, ground + 8.0));
    }
}

struct Painter<'a> {
    pixmap: &'a mut Pixmap,
    scale: f32,
    left: bool,
    shrink: Transform,
}

impl Painter<'_> {
    fn transform(&self) -> Transform {
        if self.left {
            Transform::from_row(-self.scale, 0.0, 0.0, self.scale, CANVAS * self.scale, 0.0)
        } else {
            Transform::from_scale(self.scale, self.scale)
        }
        .post_concat(self.shrink)
    }

    /// Screen position of a glyph, whose shape itself is never mirrored.
    fn place(&self, (x, y): Point) -> Transform {
        let x = if self.left { CANVAS - x } else { x };
        Transform::from_row(
            self.scale,
            0.0,
            0.0,
            self.scale,
            x * self.scale,
            y * self.scale,
        )
        .post_concat(self.shrink)
    }

    fn fill_at(&mut self, path: &Path, color: Rgb, transform: Transform) {
        self.pixmap
            .fill_path(path, &paint(color), FillRule::Winding, transform, None);
    }

    fn stroke_at(&mut self, path: &Path, width: f32, color: Rgb, transform: Transform) {
        let stroke = Stroke {
            width,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Stroke::default()
        };
        self.pixmap
            .stroke_path(path, &paint(color), &stroke, transform, None);
    }

    /// Filled shape with a 2 px outline.
    fn shape(&mut self, path: Option<Path>, color: Rgb) {
        if let Some(path) = path {
            let transform = self.transform();
            self.stroke_at(&path, 4.0, OUTLINE, transform);
            self.fill_at(&path, color, transform);
        }
    }

    /// Stroked line with a 2 px outline.
    fn line(&mut self, path: Option<Path>, width: f32, color: Rgb) {
        if let Some(path) = path {
            let transform = self.transform();
            self.stroke_at(&path, width + 4.0, OUTLINE, transform);
            self.stroke_at(&path, width, color, transform);
        }
    }

    fn glyph(&mut self, path: Option<Path>, width: f32, color: Rgb, transform: Transform) {
        if let Some(path) = path {
            self.stroke_at(&path, width + 4.0, OUTLINE, transform);
            self.stroke_at(&path, width, color, transform);
        }
    }
}

fn paint([r, g, b]: Rgb) -> Paint<'static> {
    let mut paint = Paint::default();
    paint.set_color(Color::from_rgba8(r, g, b, 255));
    paint.anti_alias = false;
    paint
}

fn polyline(points: impl IntoIterator<Item = Point>, close: bool) -> Option<Path> {
    let mut path = PathBuilder::new();
    for (index, (x, y)) in points.into_iter().enumerate() {
        if index == 0 {
            path.move_to(x, y);
        } else {
            path.line_to(x, y);
        }
    }
    if close {
        path.close();
    }
    path.finish()
}

fn circle((x, y): Point, radius: f32) -> Option<Path> {
    PathBuilder::from_circle(x, y, radius)
}

fn polar((x, y): Point, radius: f32, angle: f32) -> Point {
    (x + radius * angle.cos(), y + radius * angle.sin())
}

fn inside((x, y): Point, margin: f32) -> Point {
    (
        x.clamp(margin, CANVAS - margin),
        y.clamp(margin, CANVAS - margin),
    )
}

fn rounded_rect(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<Path> {
    let mut path = PathBuilder::new();
    path.move_to(x + r, y);
    path.line_to(x + w - r, y);
    path.quad_to(x + w, y, x + w, y + r);
    path.line_to(x + w, y + h - r);
    path.quad_to(x + w, y + h, x + w - r, y + h);
    path.line_to(x + r, y + h);
    path.quad_to(x, y + h, x, y + h - r);
    path.line_to(x, y + r);
    path.quad_to(x, y, x + r, y);
    path.close();
    path.finish()
}

/// Scale of a shape visible in `start..end`: 0 → 1.15 → 1 on entry, 1 → 0 on exit.
fn pop(t: f32, start: f32, end: f32) -> f32 {
    if t < start || t >= end {
        return 0.0;
    }
    let age = t - start;
    let grow = if age < 0.08 {
        1.15 * age / 0.08
    } else if age < 0.12 {
        1.15 - 0.15 * (age - 0.08) / 0.04
    } else {
        1.0
    };
    grow * ((end - t) / 0.1).min(1.0)
}

/// Arbitrary but repeatable; never derived from what the user typed.
fn noise(seed: u32) -> u32 {
    let mut x = seed.wrapping_mul(0x9E37_79B9) ^ 0x5F35_6495;
    x ^= x >> 16;
    x = x.wrapping_mul(0x85EB_CA6B);
    x ^ (x >> 13)
}

fn zzz(p: &mut Painter, t: f32, route: &[Point; 3]) {
    for index in 0..3 {
        let t = t - index as f32;
        if t < 0.0 {
            continue;
        }
        let age = t % 3.0;
        let u = age / 3.0;
        let size = pop(age, 0.0, 3.0);
        let (a, b, k) = if u < 0.5 {
            (route[0], route[1], u * 2.0)
        } else {
            (route[1], route[2], u * 2.0 - 1.0)
        };
        let h = (9.0 + 9.0 * u) * size;
        if h < 1.0 {
            continue;
        }
        let w = h * 0.35;
        let center = inside(
            (
                a.0 + (b.0 - a.0) * k + 3.0 * (age * 4.0).sin(),
                a.1 + (b.1 - a.1) * k,
            ),
            h / 2.0 + 5.0,
        );
        let z = polyline(
            [(-w, -h / 2.0), (w, -h / 2.0), (-w, h / 2.0), (w, h / 2.0)],
            false,
        );
        let transform = p.place(center);
        p.glyph(z, 3.0, [0xBF, 0xE3, 0xFF], transform);
    }
}

fn dizzy(p: &mut Painter, t: f32, anchors: &Anchors, layout: &Layout) {
    let size = pop(t, 0.0, 2.7);
    if size > 0.0 {
        let (mut a, mut b) = (anchors.eye_l, anchors.eye_r);
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let distance = dx.hypot(dy);
        if distance < 14.0 {
            let (ux, uy) = if distance > 0.01 {
                (dx / distance, dy / distance)
            } else {
                (1.0, 0.0)
            };
            let push = (14.0 - distance) / 2.0;
            a = (a.0 - ux * push, a.1 - uy * push);
            b = (b.0 + ux * push, b.1 + uy * push);
        }
        let radius = layout.eye_radius * size;
        for (center, direction) in [(a, 1.0), (b, -1.0)] {
            let center = inside(center, radius + 3.0);
            p.shape(circle(center, radius), WHITE);
            let spiral = polyline(
                (0..=36).map(|step| {
                    let u = step as f32 / 36.0;
                    let angle = direction * TAU * (2.25 * u + t / 0.8);
                    polar(center, (1.0 + (radius - 2.0).max(0.0) * u) * size, angle)
                }),
                false,
            );
            if let Some(spiral) = spiral {
                let transform = p.transform();
                p.stroke_at(&spiral, 2.0, OUTLINE, transform);
            }
        }
    }
    let size = pop(t, 0.55, 2.6);
    if size > 0.0 {
        let orbit = if t < 0.8 {
            (anchors.head_top.0, anchors.head_top.1 - 8.0)
        } else {
            layout.stars
        };
        for index in 0..3 {
            let angle = TAU * (t + index as f32 / 3.0);
            let center = inside(
                (orbit.0 + 22.0 * angle.cos(), orbit.1 + 7.0 * angle.sin()),
                8.0,
            );
            p.shape(star(center, 5, 5.0 * size, 2.3 * size), YELLOW);
        }
    }
}

fn star(center: Point, points: u32, outer: f32, inner: f32) -> Option<Path> {
    polyline(
        (0..points * 2).map(|index| {
            let radius = if index % 2 == 0 { outer } else { inner };
            polar(
                center,
                radius,
                -PI / 2.0 + PI * index as f32 / points as f32,
            )
        }),
        true,
    )
}

fn thought(p: &mut Painter, t: f32) {
    for (center, radius, start) in [((90.0, 46.0), 2.5, 0.1), ((96.0, 38.0), 4.0, 0.18)] {
        let size = pop(t, start, 2.4);
        if size > 0.0 {
            p.shape(circle(center, radius * size), WHITE);
        }
    }
    let size = pop(t, 0.25, 2.4);
    if size <= 0.0 {
        return;
    }
    let center = (118.0, 22.0);
    let lobes = [
        (-14.0, 2.0, 11.0),
        (-4.0, -4.0, 12.0),
        (9.0, -2.0, 12.0),
        (16.0, 3.0, 9.0),
        (2.0, 4.0, 10.0),
    ];
    let mut cloud = PathBuilder::new();
    for (x, y, radius) in lobes {
        cloud.push_circle(center.0 + x * size, center.1 + y * size, radius * size);
    }
    // Outlining the union first leaves only the outer edge dark.
    p.shape(cloud.finish(), WHITE);
    let lead = (t / 0.1) as u32 % 8;
    for index in 0..8 {
        let dot = polar(center, 9.0 * size, TAU * index as f32 / 8.0);
        let (radius, color) = if index == lead {
            (3.0, [0x3B, 0x82, 0xF6])
        } else {
            (2.0, [0xA9, 0xC4, 0xEE])
        };
        if let Some(path) = circle(dot, radius * size) {
            let transform = p.transform();
            p.fill_at(&path, color, transform);
        }
    }
}

fn impact(p: &mut Painter, t: f32, at: Point) {
    if (0.12..0.34).contains(&t) {
        for (index, (angle, length)) in [
            (-2.6_f32, 14.0),
            (-1.7, 18.0),
            (-0.6, 12.0),
            (0.4, 16.0),
            (2.7, 10.0),
        ]
        .into_iter()
        .enumerate()
        {
            let kink = if index % 2 == 0 { 0.3 } else { -0.3 };
            let crack = polyline(
                [
                    inside(at, 4.0),
                    inside(polar(at, length * 0.55, angle + kink), 4.0),
                    inside(polar(at, length, angle - kink * 0.4), 4.0),
                ],
                false,
            );
            p.line(crack, 2.0, WHITE);
        }
    }
    if (0.12..0.24).contains(&t) {
        let u = (t - 0.12) / 0.12;
        let size = if u < 0.6 {
            0.4 + 0.8 * u / 0.6
        } else {
            1.2 * (1.0 - u) / 0.4
        };
        p.shape(
            star(inside(at, 18.0), 8, 13.0 * size, 6.0 * size),
            [0xFF, 0xF3, 0xB0],
        );
    }
}

fn swoosh(p: &mut Painter, t: f32, center: Point) {
    if !(0.1..0.28).contains(&t) {
        return;
    }
    let from = 250.0_f32;
    let head = from - 100.0 * ((t - 0.1) / 0.1).min(1.0);
    let tail = from - 100.0 * ((t - 0.2) / 0.08).clamp(0.0, 1.0);
    if tail - head < 2.0 {
        return;
    }
    let edge = |step: u32, side: f32| {
        let u = step as f32 / 16.0;
        let angle = (tail + (head - tail) * u).to_radians();
        inside(polar(center, 34.0 + side * 2.5 * u, angle), 3.0)
    };
    let outline = (0..=16)
        .map(|step| edge(step, 1.0))
        .chain((0..=16).rev().map(|step| edge(step, -1.0)));
    p.shape(polyline(outline, true), WHITE);
}

fn shockwave(p: &mut Painter, t: f32, ground: f32) {
    if !(0.38..0.52).contains(&t) {
        return;
    }
    let u = (t - 0.38) / 0.14;
    let (w, h) = (20.0 + 70.0 * u, 5.0 + 9.0 * u);
    let ring = tiny_skia::Rect::from_xywh(80.0 - w / 2.0, ground - h / 2.0, w, h)
        .and_then(PathBuilder::from_oval);
    p.line(ring, 3.0, WHITE);
}

fn hearts(p: &mut Painter, t: f32) {
    for (center, height, start) in [
        ((58.0, 44.0), 10.0, 0.3),
        ((104.0, 40.0), 12.0, 0.8),
        ((80.0, 30.0), 14.0, 1.3),
    ] {
        let size = pop(t, start, start + 0.9);
        if size <= 0.0 {
            continue;
        }
        let h = height * size;
        let rise = 24.0 * (t - start) / 0.9;
        let (x, y) = inside((center.0, center.1 - rise), height / 2.0 + 3.0);
        let mut heart = PathBuilder::new();
        heart.move_to(x, y + h * 0.5);
        heart.cubic_to(
            x - h * 0.85,
            y - h * 0.05,
            x - h * 0.45,
            y - h * 0.75,
            x,
            y - h * 0.2,
        );
        heart.cubic_to(
            x + h * 0.45,
            y - h * 0.75,
            x + h * 0.85,
            y - h * 0.05,
            x,
            y + h * 0.5,
        );
        heart.close();
        p.shape(heart.finish(), [0xFF, 0x5C, 0x8A]);
    }
}

/// Flat ring on the ground with a gap that circles with the pirouette.
fn swirl(p: &mut Painter, t: f32, ground: f32) {
    if !(0.1..2.2).contains(&t) {
        return;
    }
    let from = TAU * t / 1.2;
    let ring = polyline(
        (0..=24).map(|step| {
            let angle = from + 1.5 * PI * step as f32 / 24.0;
            (80.0 + 46.0 * angle.cos(), ground + 9.0 * angle.sin())
        }),
        false,
    );
    p.line(ring, 3.0, [0xFF, 0x5C, 0x8A]);
}

/// Curved arrow over the back while the body turns over.
fn roll_arrow(p: &mut Painter, t: f32) {
    let size = pop(t, 0.1, 0.9);
    if size <= 0.0 {
        return;
    }
    let center = (80.0, 62.0);
    let at = |degrees: f32, radius: f32| polar(center, radius * size, degrees.to_radians());
    p.line(
        polyline(
            (0..=20).map(|step| at(210.0 + 6.0 * step as f32, 46.0)),
            false,
        ),
        4.0,
        WHITE,
    );
    p.shape(
        polyline([at(330.0, 38.0), at(330.0, 54.0), at(344.0, 46.0)], true),
        WHITE,
    );
}

/// Horizontal streaks trailing behind a runner.
fn speed_lines(p: &mut Painter, t: f32) {
    let shift = 8.0 * (t % 0.2) / 0.2;
    for (y, length) in [(62.0, 16.0), (80.0, 22.0), (98.0, 14.0)] {
        let right = 26.0 - shift;
        p.line(
            polyline([(right - length + 8.0, y), (right, y)], false),
            3.0,
            WHITE,
        );
    }
}

fn exclamation(p: &mut Painter, t: f32) {
    let size = pop(t, 0.22, 1.2);
    if size <= 0.0 {
        return;
    }
    let transform = p.place((132.0, 28.0)).pre_scale(size, size);
    p.glyph(
        polyline([(0.0, -14.0), (0.0, 2.0)], false),
        6.0,
        RED,
        transform,
    );
    p.glyph(
        polyline([(0.0, 12.0), (0.0, 12.2)], false),
        6.0,
        RED,
        transform,
    );
}

fn spikes(p: &mut Painter, t: f32, center: Point) {
    let size = pop(t, 0.1, 1.35);
    if size <= 0.0 {
        return;
    }
    let length = (14.5 - 2.5 * (TAU * 5.0 * t).cos()) * size;
    for index in 0..10 {
        let angle = TAU * (index as f32 + 0.5) / 10.0 - PI / 2.0;
        // Leave room for the error tag at the top.
        if angle.sin() < -0.9 {
            continue;
        }
        let base = polar(center, 60.0, angle);
        let across = angle + PI / 2.0;
        let spike = polyline(
            [
                inside(polar(base, 4.0 * size, across), 3.0),
                inside(polar(center, 60.0 + length, angle), 3.0),
                inside(polar(base, -4.0 * size, across), 3.0),
            ],
            true,
        );
        p.shape(spike, RED);
    }
}

fn error_tag(p: &mut Painter, t: f32) {
    let size = pop(t, 0.08, 1.45);
    if size <= 0.0 {
        return;
    }
    let shake = if ((t * 20.0) as u32).is_multiple_of(2) {
        2.0
    } else {
        -2.0
    };
    let transform = p.place((80.0 + shake, 17.0)).pre_scale(size, size);
    if let Some(tag) = rounded_rect(-29.0, -11.0, 58.0, 22.0, 5.0) {
        p.fill_at(&tag, OUTLINE, transform);
        p.stroke_at(&tag, 2.0, RED, transform);
    }
    for (points, color) in [
        (&[(-20.0, -5.0), (-14.0, 0.0), (-20.0, 5.0)][..], WHITE),
        (&[(-10.0, 5.0), (-2.0, 5.0)][..], WHITE),
        (&[(9.0, -5.0), (19.0, 5.0)][..], RED),
        (&[(19.0, -5.0), (9.0, 5.0)][..], RED),
    ] {
        if let Some(path) = polyline(points.iter().copied(), false) {
            p.stroke_at(&path, 2.0, color, transform);
        }
    }
}

fn question(p: &mut Painter, t: f32) {
    let size = pop(t, 0.1, 1.1);
    if size <= 0.0 {
        return;
    }
    let tilt = if t < 0.6 { 15.0 } else { -15.0 };
    let transform = p
        .place((130.0, 26.0))
        .pre_rotate(tilt)
        .pre_scale(size, size);
    let mut hook = PathBuilder::new();
    hook.move_to(-6.0, -7.0);
    hook.cubic_to(-6.0, -15.0, 7.0, -15.0, 7.0, -7.0);
    hook.cubic_to(7.0, -2.0, 0.0, -2.0, 0.0, 4.0);
    p.glyph(hook.finish(), 4.0, YELLOW, transform);
    p.glyph(
        polyline([(0.0, 11.0), (0.0, 11.2)], false),
        4.0,
        YELLOW,
        transform,
    );
}

fn chevrons(p: &mut Painter, t: f32, direction: f32) {
    let color = if direction < 0.0 {
        GREEN
    } else {
        [0xFB, 0x92, 0x3C]
    };
    let slide = direction * 14.0 * (t % 0.4) / 0.4;
    for offset in [-8.0, 8.0] {
        let y = 80.0 + offset + slide;
        let tip = y + direction * 4.0;
        let back = y - direction * 4.0;
        let chevron = polyline([(140.0, back), (147.0, tip), (154.0, back)], false);
        p.line(chevron, 4.0, color);
    }
}

fn sound_arcs(p: &mut Painter, t: f32, beak: Point) {
    if !(0.15..1.05).contains(&t) {
        return;
    }
    let count = ((t - 0.15) / 0.1) as u32 % 3 + 1;
    for radius in [8.0, 15.0, 22.0].into_iter().take(count as usize) {
        let arc = polyline(
            (0..=10).map(|step| {
                let angle = (-80.0 + 7.0 * step as f32).to_radians();
                inside(polar(beak, radius, angle), 4.0)
            }),
            false,
        );
        p.line(arc, 3.0, WHITE);
    }
}

fn equaliser(p: &mut Painter, t: f32) {
    let size = pop(t, 0.0, 1.0);
    let beat = (t / 0.08) as u32;
    for bar in 0..5 {
        let height = (6 + noise(beat * 5 + bar) % 19) as f32 * size;
        if height < 1.0 {
            continue;
        }
        let x = 59.0 + 9.0 * bar as f32;
        let rect =
            |y: f32, h: f32| tiny_skia::Rect::from_xywh(x, y, 6.0, h).map(PathBuilder::from_rect);
        p.shape(rect(32.0 - height, height), GREEN);
        if height > 18.0 {
            if let Some(top) = rect(32.0 - height, 6.0) {
                let transform = p.transform();
                p.fill_at(&top, YELLOW, transform);
            }
        }
    }
}

fn keyboard(p: &mut Painter, t: f32, (x, y): Point) {
    let slide = 16.0 * (1.0 - (t / 0.12).min(1.0));
    let y = (y + slide).min(CANVAS - 16.0);
    p.shape(
        rounded_rect(x - 43.0, y - 11.0, 86.0, 22.0, 4.0),
        [0x2B, 0x2F, 0x3A],
    );
    let tap = (t / 0.12) as u32;
    let struck = noise(tap) % 16;
    let age = t % 0.12;
    let key_at = |key: u32| {
        (
            x - 39.0 + 10.0 * (key % 8) as f32,
            y - 8.0 + 9.0 * (key / 8) as f32,
        )
    };
    for key in 0..16 {
        let (kx, ky) = key_at(key);
        let pressed = key == struck && age < 0.06;
        let drop = if pressed { 2.0 } else { 0.0 };
        if let Some(rect) =
            tiny_skia::Rect::from_xywh(kx, ky + drop, 8.0, 7.0).map(PathBuilder::from_rect)
        {
            let transform = p.transform();
            let color = if pressed { YELLOW } else { [0xE6, 0xE8, 0xEE] };
            p.fill_at(&rect, color, transform);
        }
    }
    let (kx, ky) = key_at(struck);
    let travel = 4.0 + 10.0 * age / 0.12;
    for angle in [-150.0_f32, -110.0, -70.0, -30.0] {
        let angle = angle.to_radians();
        let start = polar((kx + 4.0, ky), travel, angle);
        let end = polar((kx + 4.0, ky), travel + 6.0, angle);
        p.line(
            polyline([inside(start, 4.0), inside(end, 4.0)], false),
            2.0,
            [0x7D, 0xE3, 0xFF],
        );
    }
}

/// A puff that lives 0.3 s from `age` 0.
fn dust(p: &mut Painter, age: f32, at: Point) {
    if !(0.0..0.3).contains(&age) {
        return;
    }
    let u = age / 0.3;
    let radius = if u < 0.5 {
        3.0 + 8.0 * u
    } else {
        14.0 * (1.0 - u)
    };
    if radius < 1.0 {
        return;
    }
    for (dx, dy, k) in [(-8.0, -2.0, 0.7), (0.0, 0.0, 1.0)] {
        let center = inside((at.0 + dx * (1.0 + u), at.1 + dy * u * 3.0), 10.0);
        p.shape(circle(center, radius * k), [0xD8, 0xCF, 0xC0]);
    }
}

fn surprise(p: &mut Painter, t: f32, head: Point) {
    let size = pop(t, 0.22, 0.55);
    if size <= 0.0 {
        return;
    }
    for angle in [-140.0_f32, -90.0, -40.0] {
        let angle = angle.to_radians();
        let tick = polyline(
            [
                inside(polar(head, 14.0, angle), 4.0),
                inside(polar(head, 14.0 + 9.0 * size, angle), 4.0),
            ],
            false,
        );
        p.line(tick, 3.0, YELLOW);
    }
}

fn sweat(p: &mut Painter, t: f32) {
    // Drops leave at each end of the 0.9 s swing.
    if t < 0.225 {
        return;
    }
    let age = (t - 0.225) % 0.45;
    let size = pop(age, 0.0, 0.35);
    if size <= 0.0 {
        return;
    }
    let outward = 16.0 * age / 0.35;
    for (dx, dy) in [(0.0, 0.0), (8.0, 10.0)] {
        let (x, y) = inside((116.0 + dx + outward, 40.0 + dy - outward * 0.4), 8.0);
        let mut drop = PathBuilder::new();
        drop.move_to(x, y - 6.0 * size);
        drop.quad_to(x + 5.0 * size, y + size, x, y + 3.0 * size);
        drop.quad_to(x - 5.0 * size, y + size, x, y - 6.0 * size);
        drop.close();
        p.shape(drop.finish(), [0x6E, 0xC6, 0xFF]);
    }
}

#[cfg(test)]
mod tests {
    use super::{draw, Anchors, Layout, Scene};
    use tiny_skia::Pixmap;

    fn effect(state: &str, time: f32, facing_left: bool) -> Pixmap {
        let mut pixmap = Pixmap::new(160, 160).unwrap();
        draw(
            &mut pixmap,
            &Scene {
                state,
                time,
                facing_left,
                anchors: Anchors::default(),
                layout: &Layout::default(),
                shrink: tiny_skia::Transform::identity(),
            },
        );
        pixmap
    }

    fn drawn(pixmap: &Pixmap) -> usize {
        pixmap.pixels().iter().filter(|p| p.alpha() != 0).count()
    }

    #[test]
    fn sleeping_draws_zzz_and_idle_draws_nothing() {
        let sleep = effect("sleep", 1.5, false);
        assert!(sleep.pixel(97, 44).is_some());
        assert!(drawn(&sleep) > 100);
        assert_eq!(drawn(&effect("idle", 1.5, false)), 0);
        let left = effect("sleep", 1.5, true);
        let half = |pixmap: &Pixmap, right: bool| {
            (0..160 * 160)
                .filter(|i| (i % 160 >= 80) == right && pixmap.pixels()[*i].alpha() != 0)
                .count()
        };
        assert!(half(&sleep, true) > half(&sleep, false));
        assert!(half(&left, false) > half(&left, true));
    }

    #[test]
    fn effects_stay_opaque_and_off_the_canvas_border() {
        for state in [
            "sleep",
            "spin_fall",
            "load",
            "paw_left",
            "paw_right",
            "paw_both",
            "purr_turn",
            "hiss",
            "confuse",
            "scroll_up",
            "scroll_down",
            "meow",
            "volume",
            "typing",
            "run",
            "roll",
            "wake",
            "drag",
        ] {
            let mut visible = 0;
            for step in 0..330 {
                for left in [false, true] {
                    let pixmap = effect(state, step as f32 / 100.0, left);
                    visible += drawn(&pixmap);
                    for (i, pixel) in pixmap.pixels().iter().enumerate() {
                        let (x, y) = (i % 160, i / 160);
                        assert!(matches!(pixel.alpha(), 0 | 255), "{state}");
                        if x == 0 || y == 0 || x == 159 || y == 159 {
                            assert_eq!(pixel.alpha(), 0, "{state} at {step} touches {x},{y}");
                        }
                    }
                }
            }
            assert!(visible > 0, "{state} never draws");
        }
    }
}
