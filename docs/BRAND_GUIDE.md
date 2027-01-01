# Voice2Type brand guide

Voice2Type's visual identity is the **Calliope lyre**: a small, precise drawing of a classical lyre whose frame, strings and upright tuning pin also read as a microphone and a text cursor. Calliope is the Greek muse of eloquence, and voice typing is modern eloquence dictated aloud. The mark is deliberately geometric so it stays legible at tray sizes.

All logo files are generated from one source of truth: `tools/brand/generate_logo.py` writes the SVG geometry in `assets/logo/svg/`, rasterises it with ImageMagick into `assets/logo/png/` and `assets/logo/monochrome/`, and packs `assets/logo/voice2type.ico` and `assets/logo/voice2type.icns`. In-app icons are drawn from the same coordinates in `crates/voice2type-ui/src/icons.rs`.

## The mark

- Canvas: `128 x 128` units, with a `4` unit inset for the app tile (`120 x 120`, corner radius `27`).
- Frame: a semicircular bowl (`A24 24`, centre `64,60`) joined to two arms, a crossbar and short outward horns. Stroke `8.5`, round caps and joins.
- Strings: three vertical string lines at `54.5`, `64` and `73.5`, ending at different lengths (`72`, `83`, `70`) so the shape reads as a voice/waveform as well as a lyre. Stroke `6.0`.
- Tuning pin / cursor: an upright pin at `83.5` from `18` to `108` with short crossbars at both ends. Stroke `8.0`. It is the accent-coloured element in the light mark and doubles as a text cursor.
- The mark is never rotated, mirrored, outlined, stroked with a drop shadow, or placed inside another shape.

## Colour palette (Aegean)

The interface uses the Aegean palette exactly. Accent gold is reserved for the logo's tuning pin, tiny highlights and active selection marks; it is never used for large filled surfaces or body text. Primary teal carries interactive controls and the listening/processing microphone states.

| Token | Light | Dark | Use |
| --- | --- | --- | --- |
| background | `#FAF8F4` | `#141517` | Window canvas |
| surface | `#FFFFFF` | `#1D1F22` | Cards and panels |
| surface_raised | `#FFFFFF` | `#25282C` | Raised controls |
| surface_sunken | `#F2EEE7` | `#0E0F11` | Inputs and wells |
| border | `#E4DED4` | `#30343A` | Hairline dividers and card edges |
| border_strong | `#C6BEB0` | `#4A5058` | Emphasised boundaries |
| text | `#1C1B1A` | `#F2EFE9` | Primary text |
| text_muted | `#6B6760` | `#A5A29B` | Secondary text |
| text_faint | `#706B63` | `#94918A` | Tertiary text, still AA on surfaces |
| primary | `#1F4E5F` | `#6FB3C4` | Primary actions, focus, active mic |
| primary_hover | `#183E4D` | `#87C6D5` | Hover state |
| on_primary | `#FFFFFF` | `#0C1A20` | Text on primary |
| accent | `#B08D57` | `#CFA96E` | Lyre tuning pin, small highlights only |
| accent_soft | `#F4EDE1` | `#372F23` | Quiet accent wash |
| danger | `#B93E34` | `#F08B80` | Errors and destructive actions |
| success | `#2D6B50` | `#7CC4A0` | Verified and success states |
| warning | `#8F5A18` | `#E3AD5C` | Warnings |
| state_idle | `#6B6760` | `#A5A29B` | Idle microphone |
| state_active / state_processing | `#1F4E5F` | `#6FB3C4` | Listening and processing |
| state_paused | `#E0902F` | `#E0902F` | Paused microphone |
| state_error | `#C2483D` | `#C2483D` | Error microphone |
| glyph | `#FFFFFF` | `#FFFFFF` | State glyphs on state fills |
| bubble_bg / bubble_border / bubble_text | `#1C1B1A` / `#403D38` / `#FAF8F4` | `#25282C` / `#4A5058` / `#F2EFE9` | Live text bubble |
| menu_bg / menu_hover | `#FFFFFF` / `#ECF2F2` | `#25282C` / `#2D3C41` | Microphone context menu |
| shadow | `#1C1B1A` | `#000000` | Soft elevation only |

Light and dark surfaces keep WCAG 2.2 AA contrast for text and control labels, checked by the `theme::tests` contrast assertions in `crates/voice2type-ui/src/theme.rs`. State colours differ by **shape and colour**: Idle is a small dot/ring, Listening is a filled teal disc with sound-wave arcs, Processing is an animated ring of dots, Paused is two pause bars, and Error is an exclamation triangle. Do not rely on hue alone.

### Radii and spacing

- `RADIUS_SMALL = 6`, `RADIUS_CONTROL = 8`, `RADIUS_CARD = 12`.
- Item spacing `10 x 9`, button padding `14 x 7`, minimum interactive size `40 x 30`, scrollbar `8` wide.
- Type scale: heading `22`, body/button `14`, small `12.5` (sans-serif system font).

## Logo files and minimum sizes

| File | Use | Minimum |
| --- | --- | --- |
| `assets/logo/svg/voice2type-app-icon.svg` | Master app tile on light surfaces (`#FAF8F4` tile, teal frame, gold strings/pin) | vector |
| `assets/logo/svg/voice2type-app-icon-dark.svg` | App tile for dark surfaces | vector |
| `assets/logo/svg/voice2type-mark-light.svg` / `mark-dark.svg` | Transparent mark for light/dark backgrounds | vector |
| `assets/logo/svg/voice2type-mono-black.svg` / `mono-white.svg` | One-colour print/watermark | vector |
| `assets/logo/png/voice2type-{16,24,32,48,64,128,256,512,1024}.png` | App tile rasters | 16 px |
| `assets/logo/png/voice2type-mark-*.png` | Transparent mark rasters | 24 px |
| `assets/logo/monochrome/voice2type-mono-*.png` | Monochrome mark | 16 px |
| `assets/logo/monochrome/voice2type-tray-template-*.png` | macOS template tray icons | 16 px |
| `assets/logo/voice2type.ico` | Windows executable, installer, shortcuts (16-256 px) | 16 px |
| `assets/logo/voice2type.icns` | macOS application bundle | 16 px |

At **16 px** the mark is rendered without the tile (see `state_icon` and the monochrome files). Only the bowl, crossbar and the three upright lines survive; strings are omitted if they would fall below one physical pixel. Verify a 16 px export by viewing it at 100% and 400%: the silhouette must still read as a lyre/microphone distinct from the five microphone state glyphs. At **24 px and above** the full mark including the three strings and tuning pin is used; the tray icon uses the mono or state-coloured lyre.

## Clear space and placement

- Clear space around the app tile: at least `12` units (about 10% of the tile width) on every side.
- Clear space around the bare mark: the height of the tuning pin's end cap (`8` units).
- Minimum display size: `16 px` for favicon/tray use, `24 px` for the bare mark, `32 px` for the app tile.
- Keep the mark upright and centred. On dark wallpapers use the dark app tile; never place the light tile on a dark background without its tile.

## Don'ts

- Don't recolour the mark with arbitrary gradients, duotones or photographic textures.
- Don't add glows, outer strokes, bevels or drop shadows to the lyre itself (the tile may use only the soft shadow token when displayed as a floating app icon).
- Don't stretch, rotate, mirror, crop or redraw the strings by hand; edit `tools/brand/generate_logo.py` and regenerate every export.
- Don't use accent gold for body text, large buttons, charts or status fills.
- Don't replace the five microphone state icons with colour-only variants of the lyre.
- Don't bundle fonts in the logo folder or change the logo to resemble another product's microphone mark.

## Regenerating

```bash
python tools/brand/generate_logo.py
```

Requires Python 3.12+ and ImageMagick 7 (`magick`). The script rewrites every file under `assets/logo/`. Commit the generated assets together with any geometry change so code and installer stay in sync.
