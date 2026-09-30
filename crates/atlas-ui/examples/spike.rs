//! ATL-1: atlas-ui over atlas-fake's recording, in a window.
//!
//! `cargo run -p atlas-ui --example spike`; the recording is `cargo xtask record-spike`'s.

fn main() -> Result<(), String> {
    let fake = atlas_fake::Fake::load_spike()?;
    atlas_ui::run(Box::new(fake)).map_err(|e| e.to_string())
}
