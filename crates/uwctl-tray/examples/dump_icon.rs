//! Writes the tray icon as raw RGBA pixels, scaled up, for a look:
//! `cargo run -p uwctl-tray --example dump_icon -- target`

fn main() {
    let dir = std::env::args().nth(1).expect("output directory");
    const SIZE: usize = 64;
    const SCALE: usize = 4;
    for (name, colour) in [
        ("gaming", uwctl_tray::icon::Colour::GAMING),
        ("quiet", uwctl_tray::icon::Colour::QUIET),
        ("boost", uwctl_tray::icon::Colour::BOOST),
    ] {
        let rgba = uwctl_tray::icon::fan_icon(SIZE, colour);
        let mut out = Vec::new();
        for y in 0..SIZE * SCALE {
            for x in 0..SIZE * SCALE {
                let i = ((y / SCALE) * SIZE + x / SCALE) * 4;
                // the reader below wants opaque images: put a dark background under the fan
                let a = f32::from(rgba[i + 3]) / 255.0;
                for k in 0..3 {
                    out.push((f32::from(rgba[i + k]) * a + 24.0 * (1.0 - a)) as u8);
                }
                out.push(0xFF);
            }
        }
        std::fs::write(format!("{dir}/icon-{name}.rgba"), out).expect("write pixels");
    }
}
