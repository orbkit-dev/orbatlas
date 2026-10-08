//! The committed images the UI tests hold what they draw to (the guide's, ATL-33; the gallery's,
//! ATL-55.2): each written as a palette PNG, compared pixel for pixel, written again on request,
//! and the controls that show a comparison failing.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// The image as committed: a palette PNG of the 256 colours the window draws most, every other
/// colour (an edge of a glyph) drawn as the nearest of them, at the best compression. The same
/// pixels are the same bytes, and a guide of a few dozen windows stays a few megabytes.
pub fn png(image: &image::RgbaImage) -> Vec<u8> {
    use std::collections::HashMap;
    let rgb = image::DynamicImage::ImageRgba8(image.clone()).to_rgb8();
    let mut count: HashMap<[u8; 3], usize> = HashMap::new();
    for p in rgb.pixels() {
        *count.entry(p.0).or_default() += 1;
    }
    let mut colours: Vec<([u8; 3], usize)> = count.into_iter().collect();
    colours.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let palette: Vec<[u8; 3]> = colours.iter().take(256).map(|(c, _)| *c).collect();
    let distance = |a: [u8; 3], b: [u8; 3]| -> i32 {
        (0..3)
            .map(|i| (a[i] as i32 - b[i] as i32).pow(2))
            .sum::<i32>()
    };
    let index: HashMap<[u8; 3], u8> = colours
        .iter()
        .map(|(c, _)| {
            let nearest = (0..palette.len())
                .min_by_key(|&i| (distance(*c, palette[i]), i))
                .unwrap_or(0);
            (*c, nearest as u8)
        })
        .collect();
    let data: Vec<u8> = rgb.pixels().map(|p| index[&p.0]).collect();
    let mut bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut bytes, rgb.width(), rgb.height());
        encoder.set_color(png::ColorType::Indexed);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_palette(palette.concat());
        encoder.set_compression(png::Compression::High);
        let mut writer = encoder.write_header().expect("the PNG's header");
        writer.write_image_data(&data).expect("the PNG is encoded");
    }
    bytes
}

/// A PNG's pixels, as compared.
pub fn rgb_of(png: &[u8]) -> image::RgbImage {
    image::load_from_memory(png)
        .expect("the PNG decodes")
        .to_rgb8()
}

/// The PNGs of `dir`, by name without `.png`.
pub fn pngs(dir: &Path) -> BTreeSet<String> {
    std::fs::read_dir(dir)
        .map(|entries| {
            entries
                .filter_map(|e| e.ok())
                .filter_map(|e| {
                    e.file_name()
                        .to_str()
                        .and_then(|n| n.strip_suffix(".png"))
                        .map(str::to_string)
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Where the images of `dir` (named `shown/<name>.png` in what is said) are not what is drawn: one missing, one of other pixels, one that no
/// screenshot makes.
pub fn differences(shots: &[(String, image::RgbImage)], dir: &Path, shown: &str) -> Vec<String> {
    let mut found = Vec::new();
    for (name, rgb) in shots {
        let path = dir.join(format!("{name}.png"));
        match image::open(&path) {
            Err(e) => found.push(format!("{shown}/{name}.png: {e}")),
            Ok(committed) => {
                let committed = committed.to_rgb8();
                if committed.dimensions() != rgb.dimensions() {
                    found.push(format!(
                        "{shown}/{name}.png is {:?}, drawn {:?}",
                        committed.dimensions(),
                        rgb.dimensions()
                    ));
                } else {
                    let n = committed
                        .pixels()
                        .zip(rgb.pixels())
                        .filter(|(a, b)| a != b)
                        .count();
                    if n > 0 {
                        found.push(format!("{shown}/{name}.png: {n} pixel(s) differ"));
                    }
                }
            }
        }
    }
    let made: BTreeSet<String> = shots.iter().map(|(n, _)| n.clone()).collect();
    for extra in pngs(dir).difference(&made) {
        found.push(format!("{shown}/{extra}.png is made by no screenshot"));
    }
    found
}

/// `shots` (by name, as PNGs) written into `dir`, and every PNG none of them is removed.
pub fn write(dir: &Path, shots: &[(String, Vec<u8>)]) {
    std::fs::create_dir_all(dir).expect("the images' directory");
    let mut made = BTreeSet::new();
    for (name, png) in shots {
        std::fs::write(dir.join(format!("{name}.png")), png).expect("the image is written");
        made.insert(name.clone());
    }
    for extra in pngs(dir).difference(&made) {
        std::fs::remove_file(dir.join(format!("{extra}.png"))).expect("a stale image removed");
    }
}

/// The controls of a comparison of `shots` with `dir`: the same images with one removed, one
/// replaced by another's and one added each fail, and say so. At least two shots, which differ.
pub fn controls(shots: &[(String, image::RgbImage)], dir: &Path, shown: &str) {
    let copy = |skip: &str| {
        let scratch = Scratch::new();
        for name in pngs(dir) {
            if name != skip {
                let file = format!("{name}.png");
                std::fs::copy(dir.join(&file), scratch.0.join(&file)).expect("copied");
            }
        }
        scratch
    };
    let (first, second) = (&shots[0].0, &shots[1].0);
    let removed = copy(first);
    assert_eq!(
        differences(shots, &removed.0, shown)
            .iter()
            .filter(|d| d.starts_with(&format!("{shown}/{first}.png: ")))
            .count(),
        1,
        "a removed image passes"
    );
    let replaced = copy("");
    std::fs::copy(
        dir.join(format!("{second}.png")),
        replaced.0.join(format!("{first}.png")),
    )
    .expect("copied");
    let replaced_found = differences(shots, &replaced.0, shown);
    let a = &shots[0].1;
    let b = &shots[1].1;
    let expected = if a.dimensions() == b.dimensions() {
        format!(
            "{shown}/{first}.png: {} pixel(s) differ",
            a.pixels().zip(b.pixels()).filter(|(x, y)| x != y).count()
        )
    } else {
        format!(
            "{shown}/{first}.png is {:?}, drawn {:?}",
            b.dimensions(),
            a.dimensions()
        )
    };
    assert_eq!(replaced_found, vec![expected], "a replaced image passes");
    let added = copy("");
    std::fs::copy(dir.join(format!("{first}.png")), added.0.join("unmade.png")).expect("copied");
    assert_eq!(
        differences(shots, &added.0, shown),
        vec![format!("{shown}/unmade.png is made by no screenshot")]
    );
}

/// A fresh directory under the system's temp dir, removed when dropped.
pub struct Scratch(pub PathBuf);

impl Scratch {
    pub fn new() -> Scratch {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir =
            std::env::temp_dir().join(format!("orbatlas-images-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("scratch dir");
        Scratch(dir)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
