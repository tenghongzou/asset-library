use ab_glyph::{Font, GlyphId, FontVec, PxScale, ScaleFont, point};
use anyhow::{Result, bail};
use image::{Rgb, RgbImage};

use super::Extracted;

const LINES: [&str; 3] = ["Aa Gg 123", "永字八法", "あア한글"];

/// 把字型本身的字畫成樣張；沒有的字就跳過。
pub fn sample(bytes: &[u8]) -> Result<Extracted> {
    let font = FontVec::try_from_vec_and_index(bytes.to_vec(), 0)?;
    let mut img = RgbImage::from_pixel(640, 480, Rgb([244, 243, 240]));
    let mut lines: Vec<Vec<GlyphId>> = LINES
        .iter()
        .map(|l| l.chars().filter(|c| *c == ' ' || font.glyph_id(*c).0 != 0).collect::<String>())
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.trim().chars().map(|c| font.glyph_id(c)).collect())
        .collect();
    if lines.is_empty() {
        // 圖示與舊式符號字型沒有一般文字，直接畫前幾個有外框的字符
        let ids: Vec<GlyphId> = (1..font.glyph_count().min(500) as u16)
            .map(GlyphId)
            .filter(|g| font.outline(*g).is_some_and(|o| !o.curves.is_empty()))
            .skip(2)
            .take(12)
            .collect();
        lines = ids.chunks(4).map(<[_]>::to_vec).collect();
    }
    if lines.is_empty() {
        bail!("字型內沒有可顯示的字");
    }
    let row = 440.0 / lines.len() as f32;
    for (i, line) in lines.iter().enumerate() {
        let mut px = (row * 0.8).min(150.0);
        let width = |px: f32| {
            let f = font.as_scaled(PxScale::from(px));
            line.iter().map(|g| f.h_advance(*g)).sum::<f32>()
        };
        px *= (580.0 / width(px).max(1.0)).min(1.0);
        let f = font.as_scaled(PxScale::from(px));
        let mut x = (640.0 - width(px)) / 2.0;
        let y = 20.0 + row * i as f32 + (row - f.height()) / 2.0 + f.ascent();
        for &id in line {
            let g = id.with_scale_and_position(px, point(x, y));
            x += f.h_advance(id);
            let Some(o) = font.outline_glyph(g) else { continue };
            let b = o.px_bounds();
            o.draw(|gx, gy, cov| {
                let (px, py) = (b.min.x as i32 + gx as i32, b.min.y as i32 + gy as i32);
                if px >= 0 && py >= 0 && px < 640 && py < 480 {
                    let p = img.get_pixel_mut(px as u32, py as u32);
                    let cov = cov.clamp(0.0, 1.0);
                    p.0 = p.0.map(|v| (v as f32 * (1.0 - cov) + 28.0 * cov) as u8);
                }
            });
        }
    }
    let mut out = Extracted { image: Some(img.into()), ..Default::default() };
    out.put("glyphs", font.glyph_count());
    Ok(out)
}
