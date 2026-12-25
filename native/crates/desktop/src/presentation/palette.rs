use slint::Color;
use std::cell::Cell;

thread_local! {
    static LIGHT: Cell<bool> = const { Cell::new(false) };
}

pub fn letter(name: &str) -> String {
    name.trim().chars().next().unwrap_or('?').to_uppercase().collect()
}

fn hsl(h: f32, s: f32, l: f32) -> Color {
    let a = s * l.min(1.0 - l);
    let f = |n: f32| {
        let k = (n + h / 30.0) % 12.0;
        l - a * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)
    };
    Color::from_rgb_f32(f(0.0), f(8.0), f(4.0))
}

pub fn set_light(light: bool) {
    LIGHT.set(light);
}

pub fn tile(name: &str) -> (Color, Color) {
    let hash = name.chars().fold(0i32, |h, c| {
        let mut units = [0u16; 2];
        h.wrapping_mul(31).wrapping_add(i32::from(c.encode_utf16(&mut units)[0]))
    });
    let hue = (hash.unsigned_abs() % 360) as f32;
    if LIGHT.get() {
        (hsl(hue, 0.60, 0.92), hsl(hue, 0.45, 0.36))
    } else {
        (hsl(hue, 0.34, 0.26), hsl(hue, 0.45, 0.80))
    }
}
