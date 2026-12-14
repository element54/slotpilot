//! Scales SlotPilot's icon (`ui/public/icon.png`) to the sizes trays ask
//! for, as raw RGBA pixels in `OUT_DIR`, and on Windows puts it and the
//! version into the executable.

use std::path::{Path, PathBuf};

use image::imageops::FilterType;

const ICON: &str = "../../ui/public/icon.png";
/// Kept in step with `icon.rs`.
const SIZES: [u32; 4] = [22, 32, 48, 64];

fn main() {
    println!("cargo::rerun-if-changed={ICON}");
    println!("cargo::rerun-if-changed=build.rs");
    let out = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"));
    let icon = image::open(Path::new(ICON)).expect("read the icon");
    for size in SIZES {
        let scaled = icon.resize_exact(size, size, FilterType::Lanczos3);
        std::fs::write(
            out.join(format!("icon-{size}.rgba")),
            scaled.to_rgba8().into_raw(),
        )
        .expect("write the icon");
    }
    #[cfg(windows)]
    windows_resources(&icon, &out);
}

#[cfg(windows)]
fn windows_resources(icon: &image::DynamicImage, out: &Path) {
    use image::codecs::ico::{IcoEncoder, IcoFrame};
    let frames: Vec<IcoFrame> = [16, 24, 32, 48, 64, 128, 256]
        .into_iter()
        .map(|size| {
            let scaled = icon.resize_exact(size, size, FilterType::Lanczos3);
            IcoFrame::as_png(
                &scaled.to_rgba8(),
                size,
                size,
                image::ExtendedColorType::Rgba8,
            )
            .expect("encode the icon")
        })
        .collect();
    let path = out.join("slotpilot.ico");
    let file = std::fs::File::create(&path).expect("create the icon");
    IcoEncoder::new(file)
        .encode_images(&frames)
        .expect("write the icon");
    winresource::WindowsResource::new()
        .set_icon(path.to_str().expect("a path in Unicode"))
        .set("ProductName", "SlotPilot")
        .set("FileDescription", "SlotPilot")
        .compile()
        .expect("compile the resources");
}
