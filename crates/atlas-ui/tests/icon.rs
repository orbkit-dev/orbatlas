//! ATL-50: the desktop's window and Dock icon is OrbKit's logo, embedded and decoded.

/// The embedded PNG decodes to a 512-pixel square, clear at its corners (the padding) and opaque
/// at its centre (the orb). The control: the same bytes cut short do not decode.
#[test]
fn the_window_s_icon_is_the_logo() {
    let icon = atlas_ui::icon().expect("the icon decodes");
    assert_eq!((512, 512), (icon.width, icon.height));
    assert_eq!(512 * 512 * 4, icon.rgba.len());
    let alpha = |x: usize, y: usize| icon.rgba[(y * 512 + x) * 4 + 3];
    assert_eq!(0, alpha(0, 0));
    assert_eq!(255, alpha(256, 256));

    let committed = std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../assets/orbkit-512.png"
    ))
    .expect("assets/orbkit-512.png");
    assert!(eframe::icon_data::from_png_bytes(&committed).is_ok());
    assert!(eframe::icon_data::from_png_bytes(&committed[..committed.len() / 2]).is_err());
}
