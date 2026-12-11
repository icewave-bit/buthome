use std::fs;
use std::path::Path;

const ICONS: &[&str] = &[
    "message",
    "volume-3",
    "vibrate",
    "volume-x",
    "battery-low",
    "battery-medium",
    "battery-full",
    "zap",
    "camera",
    "alarm",
    "radio",
    "recent",
    "play",
    "2g",
    "3g",
    "4g",
    "signal-none",
    "signal-zero",
    "signal-low",
    "signal-medium",
    "signal-high",
    "signal-max",
];

fn main() {
    let mut packed = Vec::new();
    for name in ICONS {
        let path = Path::new("icons").join(format!("{name}.svg"));
        let svg = fs::read(&path).unwrap_or_else(|err| panic!("read {path:?}: {err}"));
        println!("cargo:rerun-if-changed={}", path.display());
        let options = usvg::Options::default();
        let tree = usvg::Tree::from_data(&svg, &options)
            .unwrap_or_else(|err| panic!("parse {name}: {err}"));
        let size = tree.size().to_int_size();
        let pixel = matches!(*name, "2g" | "3g" | "4g");
        let native = size.width().max(1);
        let target = if *name == "play" { 11 } else { 18 };
        let scale = if pixel {
            1.0
        } else {
            target as f32 / native as f32
        };
        let raster_w = if pixel { native } else { target };
        let raster_h = if pixel {
            size.height().max(1)
        } else {
            ((size.height() as f32) * scale).round().max(1.0) as u32
        };
        let mut pixmap = tiny_skia::Pixmap::new(raster_w, raster_h)
            .unwrap_or_else(|| panic!("pixmap {name}"));
        resvg::render(
            &tree,
            tiny_skia::Transform::from_scale(scale, scale),
            &mut pixmap.as_mut(),
        );
        let (width, height, alphas): (u32, u32, Vec<u8>) = if pixel {
            (
                raster_w,
                raster_h,
                pixmap.pixels().iter().map(|pixel| pixel.alpha()).collect(),
            )
        } else {
            (
                raster_w,
                raster_h,
                pixmap.pixels().iter().map(|pixel| pixel.alpha()).collect(),
            )
        };
        packed.extend_from_slice(&width.to_le_bytes());
        packed.extend_from_slice(&height.to_le_bytes());
        packed.extend_from_slice(&alphas);
    }
    let out = Path::new(&std::env::var("OUT_DIR").unwrap()).join("icons.bin");
    fs::write(out, packed).unwrap();
}
