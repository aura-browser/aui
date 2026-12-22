# AuraUI — language & rendering engine

**AuraUI** is the declarative interface language and rendering engine of the
Aura browser. It is **not** HTML/CSS: a document is a Flutter-style widget
tree (`Page`, `Column`, `Row`, `Card`, `Text`, `Button`, `TextField`, …) with
explicit layout and style properties, dynamic expressions, and optional
TypeLua logic.

This repository is the standalone **AUI rendering engine**. It is one of three
component repositories composed by the umbrella project
[`aura`](https://github.com/aura-browser/aura):
[`aui`](https://github.com/aura-browser/aui) (this repo),
[`logic`](https://github.com/aura-browser/logic) (TypeLua logic engine) and
[`browser`](https://github.com/aura-browser/browser) (browser engine). It has no
dependency on either: any host implements the small [`AuiHost`] trait to
provide images and receive callbacks/link clicks.

## Crates

| Crate | Role |
| --- | --- |
| `crates/aura-aui` (`aura-aui`) | The AuraUI language frontend and shared widget contract: AST, recursive-descent parser, lowering to a TypeLua chunk (`__aui_render` + `__aui_node`), line map, widget schema (`PropValue`, `WidgetNode`, 46 icon names, limits), and `ThemeTokens` palettes (light/dark). |
| `crates/aura-aui-render` (`aura-aui-render`) | The egui-based rendering engine: constraint layout (Column/Row/Stack/Positioned/Wrap/Scroll/Page/Card/Center/SizedBox/Expanded/Spacer), painting & interaction for every widget, scroll state, text editing bridge, image texture upload, vector icons, bundled fonts, `ChromeTheme`/`LayoutTheme` colors, and find-in-page helpers (`find_widgets`, `reveal_widget`). |

## Pipeline

```text
.aui source ──aura_aui::compile──▶ TypeLua chunk + line_map
                                        │  (host: aura-logic compiles TypeLua → Lua, runs sandbox,
                                        │   converts the returned tree into WidgetNode)
                                        ▼
                               WidgetNode tree (validated)
                                        │
              aura_aui_render::layout_page ──▶ LayoutTree
                                        │
              aura_aui_render::draw_page(ui, host, theme, cache, state, rect)
                                        │
                         AuiHost: lookup_image / image_state /
                                  invoke_callback / activate_link
```

- `aura_aui::compile(source)` only parses and lowers the view + script. Type
  checking and type erasure are performed by the host with the real TypeLua
  compiler (see `docs/aui-language.md` and the `aura-logic` repository).
- The host validates the runtime tree against the schema in
  `aura_aui::widget` (property names, types, ranges, required props, node /
  depth / text limits) before handing a `WidgetNode` tree to the renderer.
- Rendering is host-agnostic. A minimal embedder:

```rust
use aura_aui_render::{build_page_cache, draw_page, AuiHost, ChromeTheme, PageState};

// inside an egui frame, `viewport` is the card rect:
let cache = build_page_cache(ctx, host, tab_id, epoch, images_version, tree, viewport, &theme);
if let Some(cache) = &cache {
    draw_page(ui, host, &theme, cache, &mut page_state, viewport);
}
// keyboard scrolling (when no text field has focus):
aura_aui_render::keyboard_scroll(ui, cache, &mut page_state);
```

`AuiHost` methods:

```rust
pub trait AuiHost {
    fn lookup_image(&mut self, src: &str) -> ImageInfo;      // during layout
    fn image_state(&mut self, key: &str) -> HostImage;       // during paint
    fn invoke_callback(&mut self, widget_id: u64, prop: &str, args: &[CallbackArg], gesture: bool) -> bool;
    fn activate_link(&mut self, href: &str, new_tab: bool) -> bool;
}
```

## Language documentation

The full language reference lives in [`docs/aui-language.md`](docs/aui-language.md):
syntax, values/interpolation/expressions, `If`/`ForEach`, all 29 widgets and
their property ranges, layout rules, theme tokens, diagnostics and runtime
validation. `aura-aui` 46 icons are hand-drawn vector strokes on a 24×24 grid
(`crates/aura-aui-render/src/icons.rs`); no icon fonts or network assets.

## Design languages & regional themes

The renderer supports three design languages through `UiStyle`:

- **Vintage 1999 (default)** — a retro-futurist archive look: aged ivory paper,
  ink-green desk and panels, vermilion wax-seal accents, antique brass rules and
  verdigris light. Cormorant Garamond headings, Cinzel inscriptional capitals
  for buttons/stamps, printed paper grain, halftone fades, astrolabe/compass
  watermarks, art-nouveau corner curves, double-rule frames with brass corner
  diamonds, ticket-like panels, engraved gauges and ink-block code cards.
  Vintage uses its own archive palette in both light and dark mode.
- **Material** — Material 3: tonal surfaces, pill controls, flat depth.
- **Glass** — Liquid Glass: translucent rounded panels, smooth mesh gradients,
  specular rims, aurora glows.

Material and Glass combine with four `RegionStyle` palettes/configs:
**Japanese** (和風 sakura shoujo: blush pink, cream paper, lilac mist, rose ink,
five-petal blossoms, seigaiha waves, soft sun), **Classic** (sage and paper),
**Chinese** (新中式: rice paper, cinnabar seal, moon gate, clouds, ink-wash
hills) and **British** (racing green, parchment, brass, whisper tartan, double
rules and a crown crest). `ChromeTheme::new_styled` and
`LayoutTheme::new_styled` carry both axes; `motifs.rs` provides the shared
surface ornaments (`paint_glass_rim`, `paint_rounded_gradient`,
`paint_soft_glow`, `paint_watermark`, `paint_archive_frame`,
`paint_paper_grain`).

## Fonts

Bundled in `assets/fonts/` under the SIL Open Font License 1.1 (license files
included):

- **Plus Jakarta Sans** — Regular / Medium / SemiBold / Bold / ExtraBold (UI + body text)
- **Instrument Serif** — Regular / Italic (Material/Glass editorial display headings)
- **Cormorant Garamond** — SemiBold / Bold / Medium Italic (Vintage display serif;
  bundled instances remap digits to lining figures so `0` reads as zero)
- **Cinzel** — SemiBold / Bold (Vintage inscriptional capitals for labels,
  buttons, badges and chips)
- **Liberation Serif** — Regular / Bold / Italic (British regional display serif)
- Monospace uses egui's bundled *Hack* (typewriter keys, URLs and annotations).

A system CJK font is auto-detected for Chinese/Japanese/Korean fallback
(`AURA_CJK_FONT=/path/to/font.ttf|ttc` overrides).

## Build & test

```bash
cargo test            # 28 tests: parser/codegen/schema/widget, layout engine, themes, find/reveal helpers
cargo check
```

No cross-repository dependencies are required for this repo. In the umbrella
project it is checked out at `repos/aui/`.

## Design notes

- **No CSS**: every visual/layout decision is a widget property. Text wraps at
  the available max width; `width`/`height` accept a number, `"fill"` or
  `"auto"`.
- **Constraints layout**: parents pass min/max constraints; `width: fill`,
  `Expanded`, `Spacer`, `align`, `justify` follow Flutter-like semantics.
- **Bounded by construction**: the widget model caps nodes (5000), depth (48),
  children per node (2000) and total text (700 KB); property types and ranges
  are validated by the host before layout.
- **Rendering safety**: all painter output is clipped to the page card;
  scrolling accounts for nested scroll regions (innermost wins); rounded
  corners of gradient cards are masked with the actual color behind them.
- **Determinism**: layout only recomputes when the tree, viewport, theme or
  image version changes; scroll offsets and text-editing focus live in
  `PageState` and are keyed by stable widget ids.

## License

MIT (see `LICENSE`). Fonts under SIL OFL 1.1 (`assets/fonts/OFL-*.txt`).
