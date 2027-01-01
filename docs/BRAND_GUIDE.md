# Voice2Type brand guide

Voice2Type uses the official supplied **Voice2Type logo** everywhere the product is represented: the app icon, the onboarding and Settings sidebar headers, the system tray, the Windows executable resource, installer and shortcut icons, the Linux desktop entry/icon and the macOS app bundle. The logo artwork is not redrawn, recoloured, traced, cropped or reinterpreted by the project.

## Official logo source

| Property | Value |
| --- | --- |
| Original file | `assets/brand/voice2type-logo.png` (byte-for-byte copy of the supplied artwork, 205,172 bytes, SHA-256 `9A2639F0DCC6C4991EE412B9BF8A96BED978A0962231F205F70755ADA4AAE3F3`) |
| Format | PNG, single frame, 600 x 600 px |
| Colour mode | RGBA |
| Background | Opaque deep-teal rounded-square tile (gold lyre and pale waveform bars inside); only the four rounded corners are transparent (12,799 of 360,000 pixels, about 3.5%) |
| Larger rendering | `assets/brand/voice2type-logo.png` is the only master; sizes from 16 to 512 px are downscaled from it |

The artwork is an opaque tile with rounded transparent corners, not a transparent cut-out, so on dark or coloured surfaces it reads as a tile. Because only the corners are transparent, the source is never keyed, masked or re-tinted.

**Resolution caveats.** The supplied master is 600 x 600 px. Sizes above 600 px (the 1024 px PNG and the largest ICNS entries) are upscaled from 600 px by the generator, which prints a warning; they are not native-resolution artwork. At **16 px** the tile still reads as a dark-teal rounded square with a gold shape and pale centre, but the lyre outline and the individual waveform bars blur together and are no longer distinguishable in detail. At **24 px and above** the emblem is recognisable. There is no simplified monochrome variant, so the tray uses the same artwork at 16-32 px (state is conveyed by the tray tooltip and menu, and the floating microphone keeps its own shape-plus-colour state glyphs).

`tools/brand/generate_logo.py` reads `assets/brand/voice2type-logo.png`, copies it unchanged into `assets/brand/`, and only resamples with multi-step Lanczos to produce:

| File | Use |
| --- | --- |
| `assets/brand/voice2type-logo.png` | Official source artwork, byte-for-byte copy |
| `assets/logo/png/voice2type-{16,24,32,48,64,128,256,512,1024}.png` | App tile rasters (1024 px is upscaled from the 600 px master) |
| `assets/logo/png/voice2type-32.rgba`, `voice2type-64.rgba` | Raw RGBA buffers embedded by `voice2type-ui` for the 32 px tray icon and 64 px sidebar logo |
| `assets/logo/voice2type.ico` | Windows executable resource, installer, shortcuts (16, 24, 32, 48, 64, 128 and 256 px entries) |
| `assets/logo/voice2type.icns` | macOS application bundle (16-1024 px entries; largest entries are upscaled) |

The previous vector "Calliope lyre" artwork, SVG masters, monochrome exports and `voice2type-mark-*` rasters were removed, as were the earlier WebP/1024 px PNG copies of a different logo. In-app state glyphs (outlined microphone, filled waveform, pause bars, warning triangle) are UI controls drawn in `crates/voice2type-ui/src/icons.rs` and `overlay.rs`; they are not brand logo variants.


## Colour palette (Aegean)

The interface uses one token set for Light and Dark, and themes are applied instantly without restart. Accent gold is reserved for small highlights and active selection marks; it is never used for large filled surfaces or body text. Primary teal carries interactive controls and the listening/processing microphone states.

| Token | Light | Dark | Use |
| --- | --- | --- | --- |
| background | `#FAF8F4` | `#141517` | Window canvas |
| surface | `#FFFFFF` | `#1D1F22` | Cards and panels |
| surface_raised | `#FFFFFF` | `#25282C` | Raised controls |
| surface_sunken | `#F2EEE7` | `#0E0F11` | Inputs and wells |
| border | `#E4DED4` | `#30343A` | Hairline dividers and card edges |
| border_strong | `#9C9486` | `#626A74` | Emphasised boundaries |
| text | `#1C1B1A` | `#F2EFE9` | Primary text |
| text_muted | `#6B6760` | `#A5A29B` | Secondary text |
| text_faint | `#706B63` | `#94918A` | Tertiary text, still AA on surfaces |
| primary | `#1F4E5F` | `#6FB3C4` | Primary actions, focus, active mic |
| primary_hover | `#183E4D` | `#87C6D5` | Hover state |
| on_primary | `#FFFFFF` | `#0C1A20` | Text on primary |
| accent | `#B08D57` | `#CFA96E` | Small highlights and selection marks |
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

The theme preference is **System** (default), **Light** or **Dark**. Light and dark surfaces keep WCAG 2.2 AA contrast for text and control labels, checked by the `theme::tests` contrast assertions in `crates/voice2type-ui/src/theme.rs`. Microphone states differ by **shape and colour**: Idle is an outlined circle with a microphone glyph, Listening is a filled disc with an animated five-bar waveform and a soft pulse ring, Processing is an animated ring of dots, Paused is a pause icon, and Error is a warning triangle. Do not rely on hue alone.

### Radii and spacing

- `RADIUS_SMALL = 6`, `RADIUS_CONTROL = 8`, `RADIUS_CARD = 12`.
- Settings uses a native title bar, a `240 px` left sidebar with the logo, app name and four line-icon destinations (General, Shortcuts, Languages, Appearance), `32 px` page margins and title inset, and `8 px` base spacing.
- Floating microphone sizes: `32 px` (Small), `40 px` (Medium, default) and `52 px` (Large) logical pixels; it is draggable, never activates or takes focus, and can be hidden.
- Type scale: page title `32`, section title `16-18`, body/button `14`, small `12.5` (sans-serif system font).

## Logo usage

- Minimum display size: `16 px` for tray/shortcut icons, `24 px` for the sidebar mark, `32 px` for app icons.
- Keep the logo upright and centred, preserving the square aspect ratio and the source's white background. Do not crop to the teal tile, add a transparency mask, add shadows, outlines, glows, gradients or text overlays.
- Use the logo in the onboarding and Settings sidebar headers, tray icon, executable resource, installer and shortcut icons, Linux desktop icon and macOS bundle; the whole bitmap is used, never a redrawn approximation.
- Alternative brand marks, monochrome stencils or AI-regenerated variations are not used.

## Regenerating

```bash
python tools/brand/generate_logo.py
```

By default the generator reads `assets/brand/voice2type-logo.png`, the committed byte-for-byte copy of the official artwork. Pass `--source PATH` to refresh from another copy of the same official file. Requires Python 3.12+ with Pillow (`PIL`). The script rewrites the derived files under `assets/logo/` (and copies the source to `assets/brand/voice2type-logo.png`); commit them together with any code or installer change so the executable resource, sidebar logo, tray icon and installer stay in sync. Installer artwork (`packaging/windows/assets/*.bmp`) comes from `tools/brand/generate_installer_art.py`.
