//! `cargo xtask icon`: OrbKit's logo (assets/orbkit-logo.svg, assets/README.md) rendered to the
//! square PNGs the desktop's window and the site use (ATL-50), by the pinned resvg, no system tool.
//! The SVG is not square: each PNG pads it to a square with transparency, the logo centred. A test
//! holds the committed PNGs to a fresh render, as `--check` does.

use std::path::{Path, PathBuf};

/// The logo, as copied from orblogo.
pub const SVG: &str = "assets/orbkit-logo.svg";
/// The sides of the PNGs rendered, each written at [`png`]'s path.
pub const SIZES: [u32; 6] = [512, 256, 128, 64, 32, 16];

/// Where the PNG of side `size` lies, from the repository's root.
pub fn png(size: u32) -> String {
    format!("assets/orbkit-{size}.png")
}

pub fn run(args: &[String]) -> Result<(), String> {
    let root = crate::tools::root();
    match args {
        [] => {}
        [check] if check == "--check" => {
            let found = faults(&root)?;
            if found.is_empty() {
                println!("icon: the PNGs are what {SVG} renders to");
                return Ok(());
            }
            return Err(format!("{}\nrun cargo xtask icon", found.join("\n")));
        }
        _ => return Err("usage: cargo xtask icon [--check]".into()),
    }
    let svg = read(&root.join(SVG))?;
    for size in SIZES {
        let bytes = render(&svg, size)?;
        let path = root.join(png(size));
        std::fs::write(&path, &bytes).map_err(|e| format!("{}: {e}", path.display()))?;
        println!("icon: {} ({} bytes)", png(size), bytes.len());
    }
    Ok(())
}

fn read(path: &Path) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))
}

/// `svg` rendered as a PNG `size` pixels square: scaled so its longer side fills the square, the
/// shorter one centred between transparent margins.
pub fn render(svg: &[u8], size: u32) -> Result<Vec<u8>, String> {
    let tree = resvg::usvg::Tree::from_data(svg, &resvg::usvg::Options::default())
        .map_err(|e| format!("{SVG}: {e}"))?;
    let (w, h) = (tree.size().width(), tree.size().height());
    let side = w.max(h);
    let scale = size as f32 / side;
    let transform = resvg::tiny_skia::Transform::from_scale(scale, scale)
        .pre_translate((side - w) / 2.0, (side - h) / 2.0);
    let mut pixmap =
        resvg::tiny_skia::Pixmap::new(size, size).ok_or_else(|| format!("no {size}px pixmap"))?;
    resvg::render(&tree, transform, &mut pixmap.as_mut());
    pixmap.encode_png().map_err(|e| format!("{size}px: {e}"))
}

/// Each committed PNG under `root` that is not what [`render`] draws from `root`'s SVG, or is missing.
pub fn faults(root: &Path) -> Result<Vec<String>, String> {
    let svg = read(&root.join(SVG))?;
    let mut out = Vec::new();
    for size in SIZES {
        let path: PathBuf = root.join(png(size));
        match std::fs::read(&path) {
            Err(_) => out.push(format!("{}: missing", png(size))),
            Ok(committed) if committed != render(&svg, size)? => {
                out.push(format!("{}: not what the SVG renders to", png(size)))
            }
            Ok(_) => {}
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// AC #1: the committed PNGs are a fresh render of the committed SVG, each square and
    /// transparent at its corners (the padding). The control: a copy with one pixel changed in one
    /// PNG and another PNG removed has both faults.
    #[test]
    fn the_committed_pngs_are_what_the_svg_renders_to() {
        let root = crate::tools::root();
        assert_eq!(Vec::<String>::new(), faults(&root).expect("rendered"));
        for size in SIZES {
            let p = resvg::tiny_skia::Pixmap::decode_png(&read(&root.join(png(size))).unwrap())
                .expect("a PNG");
            assert_eq!((size, size), (p.width(), p.height()));
            assert_eq!(
                0,
                p.pixel(0, 0).unwrap().alpha(),
                "{size}: a corner is clear"
            );
            let centre = p.pixel(size / 2, size / 2).unwrap();
            assert_eq!(255, centre.alpha(), "{size}: the orb is opaque");
        }

        let copy = std::env::temp_dir().join(format!("atl-50-icon-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&copy);
        std::fs::create_dir_all(copy.join("assets")).unwrap();
        std::fs::copy(root.join(SVG), copy.join(SVG)).unwrap();
        for size in SIZES {
            std::fs::copy(root.join(png(size)), copy.join(png(size))).unwrap();
        }
        assert_eq!(Vec::<String>::new(), faults(&copy).unwrap());
        let changed = copy.join(png(64));
        let mut p = resvg::tiny_skia::Pixmap::decode_png(&read(&changed).unwrap()).unwrap();
        let px = &mut p.pixels_mut()[0];
        *px = resvg::tiny_skia::PremultipliedColorU8::from_rgba(255, 0, 0, 255).unwrap();
        std::fs::write(&changed, p.encode_png().unwrap()).unwrap();
        std::fs::remove_file(copy.join(png(16))).unwrap();
        assert_eq!(
            vec![
                "assets/orbkit-64.png: not what the SVG renders to".to_string(),
                "assets/orbkit-16.png: missing".to_string(),
            ],
            faults(&copy).unwrap()
        );
        std::fs::remove_dir_all(&copy).unwrap();
    }

    /// The desktop and the site include the PNGs this command writes. The control: a size it does
    /// not write is included nowhere.
    #[test]
    fn the_paths_are_the_ones_the_desktop_and_the_site_include() {
        let root = crate::tools::root();
        let ui = std::fs::read_to_string(root.join("crates/atlas-ui/src/lib.rs")).unwrap();
        assert!(ui.contains(&format!("include_bytes!(\"../../../{}\")", png(512))));
        let site = std::fs::read_to_string(root.join("crates/atlas-generate/src/site.rs")).unwrap();
        assert!(site.contains(&format!("include_bytes!(\"../../../{}\")", png(32))));
        assert!(site.contains(&format!("include_bytes!(\"../../../{SVG}\")")));
        assert!(!site.contains("include_bytes!(\"../../../assets/orbkit-1024.png\")"));
    }
}
