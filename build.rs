fn main() {
    #[cfg(windows)]
    {
        let logo_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/TankaAnimated.gif");
        if let Ok(bytes) = std::fs::read(logo_path) {
            use image::AnimationDecoder;
            let decoder = image::codecs::gif::GifDecoder::new(std::io::Cursor::new(bytes));
            let first_frame = decoder.ok().and_then(|decoder| decoder.into_frames().next()?.ok());
            if let Some(first_frame) = first_frame {
            let img = first_frame.into_buffer();
            let side = img.width().min(img.height());
            let x0 = (img.width() - side) / 2;
            let y0 = (img.height() - side) / 2;
            let cropped = image::imageops::crop_imm(&img, x0, y0, side, side).to_image();
            let resized = image::DynamicImage::ImageRgba8(cropped).resize_exact(256, 256, image::imageops::FilterType::Lanczos3);
            let mut rgba = resized.to_rgba8();
            let (w, h) = rgba.dimensions();
            let cx = w as f32 / 2.0;
            let cy = h as f32 / 2.0;
            let r = cx.min(cy) - 2.0;
            let r2 = r * r;
            for (x, y, px) in rgba.enumerate_pixels_mut() {
                let dx = x as f32 - cx;
                let dy = y as f32 - cy;
                if dx * dx + dy * dy > r2 {
                    px[3] = 0;
                }
            }
            let out_dir = std::env::var("OUT_DIR").unwrap_or_else(|_| ".".into());
            let ico_path = std::path::Path::new(&out_dir).join("tanka.ico");
            if image::DynamicImage::ImageRgba8(rgba)
                .save_with_format(&ico_path, image::ImageFormat::Ico)
                .is_ok()
            {
                // File/Product version follows Cargo.toml automatically.
                let major: u64 = env!("CARGO_PKG_VERSION_MAJOR").parse().unwrap_or(0);
                let minor: u64 = env!("CARGO_PKG_VERSION_MINOR").parse().unwrap_or(0);
                let patch: u64 = env!("CARGO_PKG_VERSION_PATCH").parse().unwrap_or(0);
                let version = (major << 48) | (minor << 32) | (patch << 16);
                let mut res = winres::WindowsResource::new();
                res.set_icon(&ico_path.to_string_lossy());
                res.set("CompanyName", "Yanfeii_9999");
                res.set("ProductName", "Tanka");
                res.set("FileDescription", "Tanka - Roblox Account Manager");
                res.set("LegalCopyright", "Copyright (c) 2026 Yanfeii_9999");
                res.set("OriginalFilename", "tanka.exe");
                res.set_version_info(winres::VersionInfo::FILEVERSION, version);
                res.set_version_info(winres::VersionInfo::PRODUCTVERSION, version);
                let _ = res.compile();
            }
            }
        }
    }
}
