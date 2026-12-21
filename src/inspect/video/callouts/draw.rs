//! Antialiased screen-space geometry. Keep text and its paper together during fades.
use super::{over, plan::Label, Image, Plan};

const PAPER: [u8; 4] = [251, 251, 249, 255];
const INK: [u8; 4] = [13, 19, 26, 255];

fn mix(pixel: &mut [u8; 4], color: [u8; 4], amount: f32) {
    *pixel = over(*pixel, color, amount.clamp(0., 1.));
}

pub(super) fn card(plan: &Plan, image: &mut Image, label: &Label, opacity: f32) {
    let [x, y, w, h] = label.card.rect;
    let unit = (image.w.min(image.h) as f32 / 720.).max(0.5);
    let radius = (11. * unit).round();
    let mut tile = Image::new(w, h, PAPER);
    let [r, g, b] = plan.accent;
    // Inset stripe, with the same finish as the leader pin.
    let pad = (16. * unit).round() as usize;
    for row in pad..h - pad {
        let start = row * w + pad;
        tile.pixels[start..start + (4. * unit).round() as usize].fill([r, g, b, 255]);
    }
    label.card.lettering(&plan.font, &mut tile);
    let half = [w as f32 * 0.5, h as f32 * 0.5];
    let (ex, ey) = (x + w, y + h);
    let blur = (radius * 1.3).ceil() as usize;
    for j in y.saturating_sub(blur)..(ey + blur).min(image.h) {
        for i in x.saturating_sub(blur)..(ex + blur).min(image.w) {
            let u = ((i as f32 + 0.5 - x as f32 - half[0]).abs() - half[0] + radius).max(0.);
            let v = ((j as f32 + 0.5 - y as f32 - half[1]).abs() - half[1] + radius).max(0.);
            let dist = (u * u + v * v).sqrt() - radius;
            let out = &mut image.pixels[j * image.w + i];
            if dist < 0.5 && (x..ex).contains(&i) && (y..ey).contains(&j) {
                mix(
                    out,
                    tile.pixels[(j - y) * w + i - x],
                    (0.5 - dist).min(1.) * opacity,
                );
            } else if dist < radius {
                mix(out, INK, (1. - dist / radius).powi(2) * 0.21 * opacity);
            }
        }
    }
}

pub(super) fn leader(
    image: &mut Image,
    label: &Label,
    [px, py]: [usize; 2],
    accent: [u8; 3],
    opacity: f32,
) {
    let [x, y, w, h] = label.card.rect;
    let unit = (image.w.min(image.h) as f32 / 720.).max(0.54);
    let pin = 8.5 * unit;
    let [r, g, b] = accent;
    // Start inside the rounded card. Sample a narrow band around the long axis
    // of the segment so a diagonal leader does not scan the whole screen.
    let inset = (11. * unit).ceil() as usize;
    let a = px.clamp(x + inset, x + w - inset);
    let b0 = py.clamp(y + inset, y + h - inset);
    let (dx, dy) = (a as f32 - px as f32, b0 as f32 - py as f32);
    let len2 = (dx * dx + dy * dy).max(1.);
    let vertical = dy.abs() > dx.abs();
    let (p, q, d, e) = if vertical {
        (py, px, dy, dx)
    } else {
        (px, py, dx, dy)
    };
    let pad = (pin + 2. * unit).ceil() as i32;
    for s in (0.min(d as i32) - pad)..=(0.max(d as i32) + pad) {
        let k = s as f32;
        let center = (e * (k / d).clamp(0., 1.)).round() as i32;
        for t in center - pad..=center + pad {
            let (i, j) = (p as i32 + s, q as i32 + t);
            let (i, j) = if vertical { (j, i) } else { (i, j) };
            if i < 0
                || j < 0
                || i >= image.w as i32
                || j >= image.h as i32
                || ((x..x + w).contains(&(i as usize)) && (y..y + h).contains(&(j as usize)))
            {
                continue;
            }
            let v = t as f32;
            let u = ((k * d + v * e) / len2).clamp(0., 1.);
            let distance = ((k - u * d).powi(2) + (v - u * e).powi(2)).sqrt();
            let radial = (k * k + v * v).sqrt();
            let edge = (distance - 1.65 * unit).min(radial - pin);
            let alpha = (0.5 - edge).clamp(0., 1.);
            let out = &mut image.pixels[j as usize * image.w + i as usize];
            if alpha > 0. {
                let color = over(
                    PAPER,
                    [r, g, b, 255],
                    (0.5 + 0.62 * pin - radial).clamp(0., 1.),
                );
                mix(out, color, opacity * alpha);
            } else {
                mix(out, INK, (1. - edge / (1.7 * unit)).max(0.) * 0.6 * opacity);
            }
        }
    }
}
