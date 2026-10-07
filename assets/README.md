# assets

- `orbkit-logo.svg` is OrbKit's logo, copied unchanged from the owner's orblogo directory
  (`~/src/orbkit-dev/orblogo/orbkit-logo.svg`, 2026-10-07; one day its own repository). A new
  version is copied over it, and the PNGs rendered again.
- `orbkit-512.png` … `orbkit-16.png` are that SVG rendered by `cargo xtask icon` (the pinned
  resvg), each a square with the logo centred between transparent margins. A test of xtask holds
  them to a fresh render (`cargo xtask icon --check`).

The desktop's window and Dock icon is `orbkit-512.png` (atlas-ui), the site's header mark and
favicon are the SVG and `orbkit-32.png` (atlas-generate), and the README shows `orbkit-256.png`.
