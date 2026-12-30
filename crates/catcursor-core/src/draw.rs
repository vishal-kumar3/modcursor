//! Original tiny-skia cat. Cream outline, near-black coat, gold-ring eyes.

use crate::brain::{Frame, Pose};
use tiny_skia::{Color, FillRule, Paint, PathBuilder, Pixmap, Rect, Stroke, Transform};

pub const CANVAS: u32 = 160;

const CREAM: (u8, u8, u8, u8) = (246, 236, 214, 255);
const COAT: (u8, u8, u8, u8) = (22, 20, 24, 255);
const COAT_SOFT: (u8, u8, u8, u8) = (38, 34, 40, 255);
const GOLD: (u8, u8, u8, u8) = (232, 176, 58, 255);
const PUPIL: (u8, u8, u8, u8) = (18, 14, 10, 255);
const PINK: (u8, u8, u8, u8) = (214, 122, 132, 255);
const NOSE: (u8, u8, u8, u8) = (232, 140, 148, 255);
const WHITE: (u8, u8, u8, u8) = (255, 252, 245, 255);

pub fn render(frame: &Frame, scale: f32) -> Pixmap {
    let scale = scale.clamp(0.5, 3.0);
    let size = ((CANVAS as f32) * scale).round().max(32.0) as u32;
    let mut px = Pixmap::new(size, size).expect("pixmap");
    px.fill(Color::TRANSPARENT);
    let pose = frame.pose;
    let cx = size as f32 * 0.50;
    let cy = size as f32 * 0.58 + pose.bob * scale;
    let facing_left = pose.facing.cos() < 0.0;
    let sx = if facing_left { -scale } else { scale };
    let pitch = pose.facing.sin().clamp(-1.0, 1.0);

    let xf = Transform::from_translate(cx, cy)
        .pre_concat(Transform::from_rotate(
            pose.spin.to_degrees() + pose.roll.to_degrees(),
        ))
        .pre_concat(Transform::from_scale(sx, scale));

    draw_shadow(&mut px, cx, cy + 28.0 * scale, scale, pose.lie);
    draw_tail(&mut px, xf, &pose);
    draw_body(&mut px, xf, &pose, pitch);
    draw_head(&mut px, xf, &pose, pitch);
    if pose.zzz > 0.05 {
        draw_zzz(
            &mut px,
            cx + 28.0 * scale,
            cy - 46.0 * scale,
            scale,
            pose.zzz,
        );
    }
    if pose.dizzy > 0.2 {
        draw_stars(&mut px, cx, cy - 50.0 * scale, scale, frame.pose.spin);
    }
    if frame.state == crate::brain::State::Hiss {
        draw_bang(&mut px, cx + 34.0 * scale, cy - 40.0 * scale, scale);
    }
    px
}

pub fn render_icon(size: u32) -> Pixmap {
    let frame = Frame {
        x: 0.0,
        y: 0.0,
        pose: Pose::default(),
        state: crate::brain::State::Idle,
        sound: None,
        paused: false,
        aim: None,
        strike: None,
        ball: None,
    };
    render(&frame, size as f32 / CANVAS as f32)
}

fn paint(c: (u8, u8, u8, u8)) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color_rgba8(c.0, c.1, c.2, c.3);
    p.anti_alias = true;
    p
}

fn fill_oval(
    px: &mut Pixmap,
    xf: Transform,
    x: f32,
    y: f32,
    rx: f32,
    ry: f32,
    c: (u8, u8, u8, u8),
) {
    let Some(rect) = Rect::from_xywh(x - rx, y - ry, rx * 2.0, ry * 2.0) else {
        return;
    };
    let path = PathBuilder::from_oval(rect).unwrap();
    px.fill_path(&path, &paint(c), FillRule::Winding, xf, None);
}

fn fill_circle(px: &mut Pixmap, xf: Transform, x: f32, y: f32, r: f32, c: (u8, u8, u8, u8)) {
    fill_oval(px, xf, x, y, r, r, c);
}

fn stroke(width: f32) -> Stroke {
    Stroke {
        width,
        ..Stroke::default()
    }
}

#[allow(clippy::too_many_arguments)]
fn stroke_oval(
    px: &mut Pixmap,
    xf: Transform,
    x: f32,
    y: f32,
    rx: f32,
    ry: f32,
    w: f32,
    c: (u8, u8, u8, u8),
) {
    let Some(rect) = Rect::from_xywh(x - rx, y - ry, rx * 2.0, ry * 2.0) else {
        return;
    };
    let path = PathBuilder::from_oval(rect).unwrap();
    px.stroke_path(&path, &paint(c), &stroke(w), xf, None);
}

fn draw_shadow(px: &mut Pixmap, x: f32, y: f32, scale: f32, lie: f32) {
    fill_oval(
        px,
        Transform::identity(),
        x,
        y,
        (22.0 + lie * 10.0) * scale,
        (6.0 - lie * 1.5) * scale,
        (0, 0, 0, 50),
    );
}

fn draw_tail(px: &mut Pixmap, xf: Transform, pose: &Pose) {
    let wag = pose.tail * 10.0;
    let lift = pose.sit * 8.0 - pose.lie * 6.0;
    let mut pb = PathBuilder::new();
    pb.move_to(-16.0, 8.0 + pose.lie * 6.0);
    pb.cubic_to(
        -34.0,
        4.0 - lift,
        -40.0 + wag,
        -10.0 - lift,
        -28.0 + wag,
        -22.0 - lift,
    );
    pb.cubic_to(-22.0 + wag, -16.0 - lift, -24.0, 0.0, -14.0, 10.0);
    pb.close();
    if let Some(path) = pb.finish() {
        px.fill_path(&path, &paint(CREAM), FillRule::Winding, xf, None);
    }
    let mut pb = PathBuilder::new();
    pb.move_to(-16.0, 8.0 + pose.lie * 6.0);
    pb.cubic_to(
        -32.0,
        5.0 - lift,
        -37.0 + wag,
        -8.0 - lift,
        -27.0 + wag,
        -19.0 - lift,
    );
    pb.cubic_to(-22.0 + wag, -14.0 - lift, -23.0, 1.0, -14.0, 9.0);
    pb.close();
    if let Some(path) = pb.finish() {
        px.fill_path(&path, &paint(COAT), FillRule::Winding, xf, None);
    }
}

fn draw_body(px: &mut Pixmap, xf: Transform, pose: &Pose, pitch: f32) {
    let sit = pose.sit;
    let lie = pose.lie;
    let stretch = pose.stretch;
    let by = 10.0 + sit * 6.0 + lie * 10.0 - stretch * 4.0;
    let rx = 20.0 + lie * 10.0 + stretch * 8.0;
    let ry = 14.0 - sit * 2.0 - lie * 5.0 + stretch * 2.0;
    fill_oval(px, xf, 0.0, by, rx + 2.4, ry + 2.4, CREAM);
    fill_oval(px, xf, 0.0, by, rx, ry, COAT);

    let step = pose.gait.sin();
    let mut paw = |side: f32, phase: f32, lift: f32| {
        let x = side * (10.0 + lie * 6.0);
        let y = by + ry - 2.0 + phase * 3.0 - lift * 10.0;
        fill_oval(px, xf, x, y, 5.2, 4.0, CREAM);
        fill_oval(px, xf, x, y, 4.0, 3.0, COAT_SOFT);
    };
    paw(-1.0, step, pose.paw_l);
    paw(1.0, -step, pose.paw_r);
    if lie < 0.6 {
        paw(-0.55, -step, 0.0);
        paw(0.55, step, 0.0);
    }
    let _ = pitch;
}

fn draw_head(px: &mut Pixmap, xf: Transform, pose: &Pose, pitch: f32) {
    let sit = pose.sit;
    let lie = pose.lie;
    let hx = 8.0 + lie * 10.0;
    let hy = -16.0 + sit * 8.0 + lie * 18.0 + pitch * 4.0;
    let ear_drop = pose.ear_flat * 8.0 + pose.sleep * 3.0;

    ear(
        px,
        xf,
        hx - 11.0,
        hy - 12.0 + ear_drop,
        -18.0 - pose.ear_flat * 20.0,
    );
    ear(
        px,
        xf,
        hx + 10.0,
        hy - 12.0 + ear_drop,
        16.0 + pose.ear_flat * 20.0,
    );

    fill_circle(px, xf, hx, hy, 18.4, CREAM);
    fill_circle(px, xf, hx, hy, 16.2, COAT);

    let eye_y = hy - 1.0 + pose.look_y * 1.4;
    let look = pose.look_x * 1.6;
    eye(px, xf, hx - 6.2 + look, eye_y, pose.eye_open, pose.dizzy);
    eye(px, xf, hx + 6.4 + look, eye_y, pose.eye_open, pose.dizzy);

    fill_oval(px, xf, hx + 0.4, hy + 6.2, 2.3, 1.6, NOSE);
    if pose.mouth > 0.15 {
        fill_oval(
            px,
            xf,
            hx + 0.4,
            hy + 10.0,
            3.2,
            1.4 + pose.mouth * 2.4,
            PINK,
        );
    } else {
        let mut pb = PathBuilder::new();
        pb.move_to(hx - 3.0, hy + 9.0);
        pb.quad_to(hx + 0.4, hy + 11.2, hx + 3.6, hy + 9.0);
        if let Some(path) = pb.finish() {
            px.stroke_path(&path, &paint(CREAM), &stroke(1.1), xf, None);
        }
    }

    whisker(px, xf, hx - 8.0, hy + 6.0, -16.0, hy + 4.0);
    whisker(px, xf, hx - 8.0, hy + 8.0, -16.0, hy + 9.5);
    whisker(px, xf, hx + 8.0, hy + 6.0, hx + 18.0, hy + 4.0);
    whisker(px, xf, hx + 8.0, hy + 8.0, hx + 18.0, hy + 9.5);
}

fn ear(px: &mut Pixmap, xf: Transform, x: f32, y: f32, tilt: f32) {
    let rot = Transform::from_rotate_at(tilt, x, y);
    let t = xf.pre_concat(rot);
    let mut pb = PathBuilder::new();
    pb.move_to(x - 6.5, y + 6.0);
    pb.line_to(x, y - 12.0);
    pb.line_to(x + 6.5, y + 6.0);
    pb.close();
    if let Some(path) = pb.finish() {
        px.fill_path(&path, &paint(CREAM), FillRule::Winding, t, None);
    }
    let mut pb = PathBuilder::new();
    pb.move_to(x - 4.4, y + 5.0);
    pb.line_to(x, y - 8.6);
    pb.line_to(x + 4.4, y + 5.0);
    pb.close();
    if let Some(path) = pb.finish() {
        px.fill_path(&path, &paint(COAT), FillRule::Winding, t, None);
    }
    let mut pb = PathBuilder::new();
    pb.move_to(x - 2.2, y + 3.4);
    pb.line_to(x, y - 4.6);
    pb.line_to(x + 2.2, y + 3.4);
    pb.close();
    if let Some(path) = pb.finish() {
        px.fill_path(&path, &paint(PINK), FillRule::Winding, t, None);
    }
}

fn eye(px: &mut Pixmap, xf: Transform, x: f32, y: f32, open: f32, dizzy: f32) {
    if open < 0.15 {
        let mut pb = PathBuilder::new();
        pb.move_to(x - 4.2, y);
        pb.quad_to(x, y + 1.6, x + 4.2, y);
        if let Some(path) = pb.finish() {
            px.stroke_path(&path, &paint(GOLD), &stroke(1.4), xf, None);
        }
        return;
    }
    fill_circle(px, xf, x, y, 5.1, GOLD);
    fill_circle(px, xf, x, y, 3.5, WHITE);
    if dizzy > 0.3 {
        stroke_oval(px, xf, x, y, 2.2, 2.2, 1.1, PUPIL);
    } else {
        fill_oval(px, xf, x, y, 1.5, 2.6 * open.max(0.3), PUPIL);
        fill_circle(px, xf, x + 1.1, y - 1.2, 0.7, WHITE);
    }
}

fn whisker(px: &mut Pixmap, xf: Transform, x0: f32, y0: f32, x1: f32, y1: f32) {
    let mut pb = PathBuilder::new();
    pb.move_to(x0, y0);
    pb.line_to(x1, y1);
    if let Some(path) = pb.finish() {
        px.stroke_path(&path, &paint(CREAM), &stroke(1.0), xf, None);
    }
}

fn draw_zzz(px: &mut Pixmap, x: f32, y: f32, scale: f32, a: f32) {
    let c = (246, 236, 214, (180.0 * a) as u8);
    for (i, s) in [(0.0, 7.0), (8.0, 5.0), (14.0, 3.5)].iter().enumerate() {
        let yy = y - i as f32 * 8.0 * scale;
        let mut pb = PathBuilder::new();
        pb.move_to(x, yy);
        pb.line_to(x + s.1 * scale, yy);
        pb.line_to(x, yy + s.1 * scale);
        pb.line_to(x + s.1 * scale, yy + s.1 * scale);
        if let Some(path) = pb.finish() {
            let line = stroke(1.6 * scale);
            px.stroke_path(&path, &paint(c), &line, Transform::identity(), None);
        }
    }
}

fn draw_stars(px: &mut Pixmap, x: f32, y: f32, scale: f32, spin: f32) {
    for i in 0..3 {
        let a = spin + i as f32 * 2.1;
        fill_circle(
            px,
            Transform::identity(),
            x + a.cos() * 16.0 * scale,
            y + a.sin() * 8.0 * scale,
            2.2 * scale,
            GOLD,
        );
    }
}

fn draw_bang(px: &mut Pixmap, x: f32, y: f32, scale: f32) {
    fill_oval(
        px,
        Transform::identity(),
        x,
        y,
        5.0 * scale,
        5.0 * scale,
        GOLD,
    );
    fill_oval(
        px,
        Transform::identity(),
        x,
        y - 1.2 * scale,
        1.1 * scale,
        2.4 * scale,
        COAT,
    );
    fill_circle(
        px,
        Transform::identity(),
        x,
        y + 2.6 * scale,
        0.9 * scale,
        COAT,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brain::{CatBrain, Input};

    #[test]
    fn every_reaction_renders_through_its_whole_animation() {
        for name in [
            "meow",
            "hiss",
            "confuse",
            "shake",
            "purr",
            "stretch",
            "sleep",
            "wake",
            "roll",
            "paw-left",
            "paw-right",
            "paw-both",
        ] {
            let mut brain = CatBrain::new(1.0);
            for i in 0..80 {
                let frame = brain.tick(&Input {
                    pointer_x: 40.0,
                    pointer_y: 40.0,
                    buttons: Default::default(),
                    scroll: 0.0,
                    dt: 0.05,
                    time: i as f32 * 0.05,
                    replace_cursor: false,
                    events: if i == 0 {
                        vec![crate::brain::ExternalEvent::React(name.into())]
                    } else {
                        vec![]
                    },
                });
                if i % 4 != 0 {
                    continue;
                }
                for scale in [0.5, 3.0] {
                    let px = render(&frame, scale);
                    assert!(
                        px.pixels().iter().any(|p| p.alpha() > 20),
                        "{name} frame {i} is blank"
                    );
                }
            }
        }
    }

    #[test]
    fn render_has_visible_pixels() {
        let mut brain = CatBrain::new(1.0);
        let frame = brain.tick(&Input {
            pointer_x: 40.0,
            pointer_y: 40.0,
            buttons: Default::default(),
            scroll: 0.0,
            dt: 0.016,
            time: 0.0,
            replace_cursor: false,
            events: vec![],
        });
        let px = render(&frame, 1.0);
        let opaque = px.pixels().iter().filter(|p| p.alpha() > 20).count();
        assert!(
            opaque > 200,
            "cat should cover a visible blob, got {opaque}"
        );
    }
}
