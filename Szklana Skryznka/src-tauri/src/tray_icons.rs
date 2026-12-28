//! Procedural 32x32 anti-aliased RGBA icons for colored native tray menu items.
//! Keeps the native OS tray menu lightweight (zero extra WebView RAM) while adding
//! crisp, Studio Dark-palette visual indicators on macOS, Windows, and Linux.

use tauri::image::Image;

const SIZE: usize = 32;

fn new_canvas() -> Vec<u8> {
    vec![0u8; SIZE * SIZE * 4]
}

fn blend_pixel(buf: &mut [u8], x: i32, y: i32, r: u8, g: u8, b: u8, a: f32) {
    if x < 0 || y < 0 || x >= SIZE as i32 || y >= SIZE as i32 || a <= 0.0 {
        return;
    }
    let idx = ((y as usize) * SIZE + (x as usize)) * 4;
    let src_a = a.clamp(0.0, 1.0);
    let dst_a = buf[idx + 3] as f32 / 255.0;
    let out_a = src_a + dst_a * (1.0 - src_a);
    if out_a <= 0.0001 {
        return;
    }
    let blend = |src: u8, dst: u8| -> u8 {
        let v = ((src as f32 * src_a) + (dst as f32 * dst_a * (1.0 - src_a))) / out_a;
        v.round().clamp(0.0, 255.0) as u8
    };
    buf[idx] = blend(r, buf[idx]);
    buf[idx + 1] = blend(g, buf[idx + 1]);
    buf[idx + 2] = blend(b, buf[idx + 2]);
    buf[idx + 3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
}

/// Glowing radial status orb (e.g. Orange = ON AIR, Emerald = Connected, Cyan = Active, Rose = Off/Stop).
pub fn status_orb(r: u8, g: u8, b: u8) -> Image<'static> {
    let mut buf = new_canvas();
    let cx = (SIZE as f32 - 1.0) / 2.0;
    let cy = (SIZE as f32 - 1.0) / 2.0;
    let core_r = 8.5_f32;
    let halo_r = 14.0_f32;

    for y in 0..SIZE as i32 {
        for x in 0..SIZE as i32 {
            let dx = x as f32 - cx;
            let dy = y as f32 - cy;
            let dist = (dx * dx + dy * dy).sqrt();

            if dist <= halo_r {
                // Soft outer halo
                let halo_alpha = ((1.0 - (dist / halo_r)) * 0.42).clamp(0.0, 0.42);
                blend_pixel(&mut buf, x, y, r, g, b, halo_alpha);
            }
            if dist <= core_r + 1.0 {
                let aa = (core_r + 0.5 - dist).clamp(0.0, 1.0);
                // Specular highlight toward top-left for glossy broadcast LED feel
                let hdx = x as f32 - (cx - 2.6);
                let hdy = y as f32 - (cy - 2.6);
                let hdist = (hdx * hdx + hdy * hdy).sqrt();
                let lift = ((1.0 - hdist / 6.0).clamp(0.0, 1.0)) * 0.45;
                let cr = (r as f32 + (255.0 - r as f32) * lift).round().clamp(0.0, 255.0) as u8;
                let cg = (g as f32 + (255.0 - g as f32) * lift).round().clamp(0.0, 255.0) as u8;
                let cb = (b as f32 + (255.0 - b as f32) * lift).round().clamp(0.0, 255.0) as u8;
                blend_pixel(&mut buf, x, y, cr, cg, cb, aa);
            }
        }
    }
    Image::new_owned(buf, SIZE as u32, SIZE as u32)
}

/// Rounded colored badge with a simple crisp inner glyph.
fn rounded_badge(r: u8, g: u8, b: u8) -> Vec<u8> {
    let mut buf = new_canvas();
    let pad = 3.0_f32;
    let radius = 7.0_f32;
    let max = SIZE as f32 - 1.0 - pad;

    for y in 0..SIZE as i32 {
        for x in 0..SIZE as i32 {
            let fx = x as f32;
            let fy = y as f32;
            let qx = (fx - (pad + radius)).min(0.0).abs().max((fx - (max - radius)).max(0.0));
            let qy = (fy - (pad + radius)).min(0.0).abs().max((fy - (max - radius)).max(0.0));
            let dist = (qx * qx + qy * qy).sqrt() - radius;
            if dist <= 0.75 {
                let aa = (0.75 - dist).clamp(0.0, 1.0);
                // Subtle top-to-bottom vertical sheen
                let sheen = (1.0 - (fy / SIZE as f32)) * 0.14;
                let cr = (r as f32 + (255.0 - r as f32) * sheen).round().clamp(0.0, 255.0) as u8;
                let cg = (g as f32 + (255.0 - g as f32) * sheen).round().clamp(0.0, 255.0) as u8;
                let cb = (b as f32 + (255.0 - b as f32) * sheen).round().clamp(0.0, 255.0) as u8;
                blend_pixel(&mut buf, x, y, cr, cg, cb, aa);
            }
        }
    }
    buf
}

fn fill_rect(buf: &mut [u8], rect: (i32, i32, i32, i32), rgba: (u8, u8, u8, f32)) {
    let (x0, y0, x1, y1) = rect;
    let (r, g, b, a) = rgba;
    for y in y0..=y1 {
        for x in x0..=x1 {
            blend_pixel(buf, x, y, r, g, b, a);
        }
    }
}

/// Cyan/sky globe badge for "Open Web Player".
pub fn web_player_icon() -> Image<'static> {
    let mut buf = rounded_badge(6, 182, 212); // cyan-500
    let cx = 15.5_f32;
    let cy = 15.5_f32;
    for y in 0..SIZE as i32 {
        for x in 0..SIZE as i32 {
            let dx = x as f32 - cx;
            let dy = y as f32 - cy;
            let d = (dx * dx + dy * dy).sqrt();
            // Outer circle ring + equator + meridian
            if (d - 7.0).abs() <= 1.1 || (d <= 7.0 && (dy.abs() <= 0.9 || (dx / 0.52).hypot(dy) <= 7.4 && ((dx / 0.52).hypot(dy) - 6.6).abs() <= 1.2)) {
                blend_pixel(&mut buf, x, y, 255, 255, 255, 0.92);
            }
        }
    }
    Image::new_owned(buf, SIZE as u32, SIZE as u32)
}

/// Indigo badge with link bars for "Copy LAN Stream URL".
pub fn copy_link_icon() -> Image<'static> {
    let mut buf = rounded_badge(99, 102, 241); // indigo-500
    fill_rect(&mut buf, (9, 11, 15, 20), (255, 255, 255, 0.92));
    fill_rect(&mut buf, (11, 13, 13, 18), (99, 102, 241, 1.0));
    fill_rect(&mut buf, (16, 11, 22, 20), (255, 255, 255, 0.92));
    fill_rect(&mut buf, (18, 13, 20, 18), (99, 102, 241, 1.0));
    fill_rect(&mut buf, (13, 15, 18, 16), (255, 255, 255, 0.96));
    Image::new_owned(buf, SIZE as u32, SIZE as u32)
}

/// Orange/amber TV screen badge for "Open TV Window".
pub fn tv_window_icon() -> Image<'static> {
    let mut buf = rounded_badge(249, 115, 22); // orange-500 (onair)
    // Screen outline
    fill_rect(&mut buf, (8, 9, 23, 19), (255, 255, 255, 0.95));
    fill_rect(&mut buf, (10, 11, 21, 17), (249, 115, 22, 1.0));
    // Stand
    fill_rect(&mut buf, (14, 20, 17, 21), (255, 255, 255, 0.95));
    fill_rect(&mut buf, (11, 22, 20, 23), (255, 255, 255, 0.95));
    Image::new_owned(buf, SIZE as u32, SIZE as u32)
}

/// Rose stop-square badge for "Stop Live Transcode" / "Quit".
pub fn stop_badge_icon() -> Image<'static> {
    let mut buf = rounded_badge(244, 63, 94); // rose-500
    fill_rect(&mut buf, (11, 11, 20, 20), (255, 255, 255, 0.95));
    Image::new_owned(buf, SIZE as u32, SIZE as u32)
}

/// Amber folder badge for "Watched Folders" / "Scan Now".
pub fn folder_badge_icon() -> Image<'static> {
    let mut buf = rounded_badge(245, 158, 11); // amber-500
    fill_rect(&mut buf, (8, 10, 15, 12), (255, 255, 255, 0.95));
    fill_rect(&mut buf, (8, 12, 23, 21), (255, 255, 255, 0.95));
    Image::new_owned(buf, SIZE as u32, SIZE as u32)
}

/// Emerald play/open badge for "Open Szklana Skryznka".
pub fn open_app_icon() -> Image<'static> {
    let mut buf = rounded_badge(16, 185, 129); // emerald-500
    // Crisp right-pointing triangle
    for y in 10i32..=21 {
        let half = (y - 15).abs();
        let max_x = 21 - half;
        for x in 12..=max_x {
            blend_pixel(&mut buf, x, y, 255, 255, 255, 0.95);
        }
    }
    Image::new_owned(buf, SIZE as u32, SIZE as u32)
}

/// Predefined semantic color orbs.
pub fn orb_onair() -> Image<'static> { status_orb(249, 115, 22) }      // Orange #F97316
pub fn orb_emerald() -> Image<'static> { status_orb(16, 185, 129) }    // Emerald #10B981
pub fn orb_cyan() -> Image<'static> { status_orb(6, 182, 212) }        // Cyan #06B6D4
pub fn orb_amber() -> Image<'static> { status_orb(245, 158, 11) }      // Amber #F59E0B
pub fn orb_rose() -> Image<'static> { status_orb(244, 63, 94) }        // Rose #F43F5E
pub fn orb_indigo() -> Image<'static> { status_orb(129, 140, 248) }    // Indigo #818CF8
pub fn orb_slate() -> Image<'static> { status_orb(100, 116, 139) }     // Slate #64748B

#[cfg(test)]
mod tray_icon_tests {
    use super::*;

    #[test]
    fn procedural_tray_icons_have_valid_rgba_dimensions_and_visible_pixels() {
        let icons = [
            orb_onair(),
            orb_emerald(),
            orb_cyan(),
            orb_amber(),
            orb_rose(),
            orb_slate(),
            web_player_icon(),
            copy_link_icon(),
            tv_window_icon(),
            stop_badge_icon(),
            folder_badge_icon(),
            open_app_icon(),
        ];
        for img in icons {
            assert_eq!(img.width(), SIZE as u32);
            assert_eq!(img.height(), SIZE as u32);
            assert_eq!(img.rgba().len(), SIZE * SIZE * 4);
            assert!(
                img.rgba().chunks_exact(4).any(|px| px[3] > 200),
                "Icon should have opaque colored pixels"
            );
        }
    }
}
