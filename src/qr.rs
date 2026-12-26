use anyhow::{Context, Result};
use image::{GrayImage, Luma};
use qrcode::render::svg;
use qrcode::{EcLevel, QrCode};
use std::io::Cursor;

pub fn generate_qr_svg(content: &str, dark_hex: &str, light_hex: &str) -> Result<String> {
    let code = QrCode::with_error_correction_level(content.as_bytes(), EcLevel::M)
        .context("Failed to encode QR content")?;
    let svg_str = code
        .render::<svg::Color>()
        .min_dimensions(280, 280)
        .quiet_zone(true)
        .dark_color(svg::Color(dark_hex))
        .light_color(svg::Color(light_hex))
        .build();
    Ok(svg_str)
}

pub fn generate_qr_png(content: &str, scale: u32) -> Result<Vec<u8>> {
    let code = QrCode::with_error_correction_level(content.as_bytes(), EcLevel::M)
        .context("Failed to encode QR content")?;

    let scale = scale.clamp(4, 24);
    let quiet_modules: u32 = 4;
    let width_modules = code.width() as u32;
    let total_modules = width_modules + quiet_modules * 2;
    let img_size = total_modules * scale;

    let mut img = GrayImage::from_pixel(img_size, img_size, Luma([255u8]));
    let colors = code.to_colors();

    for y in 0..width_modules {
        for x in 0..width_modules {
            let idx = (y * width_modules + x) as usize;
            if colors[idx] == qrcode::Color::Dark {
                let px0 = (x + quiet_modules) * scale;
                let py0 = (y + quiet_modules) * scale;
                for dy in 0..scale {
                    for dx in 0..scale {
                        img.put_pixel(px0 + dx, py0 + dy, Luma([18u8]));
                    }
                }
            }
        }
    }

    let mut buf = Vec::new();
    img.write_to(&mut Cursor::new(&mut buf), image::ImageFormat::Png)
        .context("Failed to write QR PNG bytes")?;
    Ok(buf)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn qr_svg_and_png_generate() {
        let sample = "https://example.invalid/p/AbCdEf123456";
        let svg = generate_qr_svg(sample, "#1A1918", "#FFFFFF").unwrap();
        assert!(svg.contains("<svg"));
        assert!(svg.contains("</svg>"));

        let png = generate_qr_png(sample, 8).unwrap();
        assert!(png.starts_with(&[137, 80, 78, 71]));
    }
}
