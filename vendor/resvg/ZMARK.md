# ZMark local changes

Library sources and licenses from crates.io resvg 0.49.0
(upstream 66ee0dc7d787d7e0b0ab3085b7849f78838cf2ba). CLI and examples omitted.

- src/render.rs and src/clip.rs adapt the ZMark c8fb7eb optimizations for
  unfiltered isolated layers and clip paths. Keep filter input bounds intact.
- src/render.rs also skips offscreen subtrees, paths and image decoding.

When updating resvg, keep the app version pin and Cargo patch in sync.
Check zoomed crops, nested clips, PNG labels and offscreen filter samples
before removing the patch or relaxing the app's filter guard.
