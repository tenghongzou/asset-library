//! 從 `brand/*.svg` 產生程式圖示：`cargo run --example icons`。改過 SVG 後執行一次，產物要一起提交。

use std::fs;

use anyhow::{Context, Result};
use image::ExtendedColorType::Rgba8;
use image::codecs::ico::{IcoEncoder, IcoFrame};
use resvg::{tiny_skia, usvg};

/// 小尺寸各有專用的簡化版，線條才會對齊像素。
fn source(size: u32) -> &'static str {
    match size {
        0..=16 => "brand/icon-16.svg",
        17..=20 => "brand/icon-20.svg",
        21..=24 => "brand/icon-24.svg",
        _ => "brand/icon.svg",
    }
}

fn render(size: u32) -> Result<Vec<u8>> {
    let tree = usvg::Tree::from_data(&fs::read(source(size))?, &usvg::Options::default(), &usvg::Resolvers::default())?;
    let mut map = tiny_skia::Pixmap::new(size, size).context("尺寸無效")?;
    let scale = size as f32 / tree.size().width();
    resvg::render(&tree, tiny_skia::Transform::from_scale(scale, scale), &mut map.as_mut());
    // tiny-skia 的顏色已預乘透明度，圖示檔要的是未預乘
    Ok(map.pixels().iter().flat_map(|p| { let c = p.demultiply(); [c.red(), c.green(), c.blue(), c.alpha()] }).collect())
}

fn main() -> Result<()> {
    let sizes = [16, 20, 24, 32, 40, 48, 64, 256];
    let frames = sizes
        .iter()
        .map(|&s| Ok(IcoFrame::as_png(&render(s)?, s, s, Rgba8)?))
        .collect::<Result<Vec<_>>>()?;
    IcoEncoder::new(fs::File::create("desktop/icons/icon.ico")?).encode_images(&frames)?;
    image::save_buffer("desktop/icons/icon.png", &render(256)?, 256, 256, Rgba8)?;
    for s in [16, 20, 24, 32] {
        image::save_buffer(format!("desktop/icons/tray-{s}.png"), &render(s)?, s, s, Rgba8)?;
    }
    fs::copy("brand/icon.svg", "web/public/icon.svg")?;
    Ok(())
}
