# Arcanix themes: format, inheritance, light theme, editor

Status: approved 2026-12-13. Builds on `2026-12-12-arcanix-design-system-design.md`.

## Goal

Arcanix ships one theme today (`src/theme/default.json`: 6 user fields, 102 tokens,
dark mode hard-coded). Make themes a first-class, data-only extension point:
authors derive new themes from a base, override what they need, and do it in a
live editor inside the gallery.

## Theme = folder

```
themes/<id>/
  theme.json
  fonts/  icons/  images/
```

`theme.json`:

```json
{
  "formatVersion": 2,
  "id": "my-theme",
  "name": "My theme",
  "extends": "arcanix",
  "tokens":      { "accent": "#FFB893" },
  "fields":      [ ... ],
  "fonts":       { "display": "fonts/X.ttf" },
  "icons":       { "timer": "icons/timer.svg" },
  "backgrounds": { "window": { ... } }
}
```

- Built in: `arcanix` (the base, everything defined) and `arcanix-light`
  (`extends: "arcanix"`).
- User themes: `%APPDATA%/Arcanix/themes` on Windows, `~/.config/arcanix/themes`
  on Linux.
- `extends` resolves as a chain (cycles and unknown ids are load errors). The chain
  is flattened at load into one token set; only the base must define every token.
- A derived theme stores only what differs, so it picks up tokens added to the
  base later.

## What a theme may change

| Section | Rule |
|---|---|
| `tokens` | Any *free* token, one by one, at any level of the chain. Type must match the base. Tokens bound to a setting (`{"setting": …}`) or owned by a field option's bundle are not free: a patch touching them is rejected with "change it through field <key>". |
| `fields` | Partial: by `key`, a patch may change `label`, `default`, replace `presets`, and per option value replace that option's `label` and bundle `tokens`. New fields need the full definition. Kind and bounds of inherited fields never change. |
| `fonts` | Role (`display`, `title`, `strong`, `body`, `caption`, or `*` for all) → font file. The family name is read from the file; a file that does not parse, or a role without a file, uses the parent's font. |
| `icons` | Icon name (`Icon` enum, kebab-case) → SVG inside the theme folder. |
| `backgrounds` | Keys `window`, `card`, `example`: solid, washes (≤ 6 gradient layers, as `Surface::Wash`), or a PNG, JPEG or WebP image from `images/` with fit `cover` or `contain`. Images are required, iced uses `image-without-codecs` with only these three codecs enabled. |

Precedence when resolving a theme: base tokens → each ancestor's free tokens in
chain order → option bundles of the user's current settings → setting values.
Since patches cannot touch bundle-owned or setting-bound tokens, no layer can
silently undo another.

Every asset remembers the folder of the theme that declared it; a child inherits
its parent's assets with the parent's folder.

## Safety

- Themes are data only; no code, no expressions beyond what the format defines.
- Paths are relative, resolved inside the declaring theme's folder; `..`, absolute
  and drive paths, and symlinks/junctions leaving the folder are rejected. Only
  regular files.
- Files are opened once and read with a bounded reader (no check-then-read race).
  Limits per file: fonts 4 MB, images 8 MB and 4096×4096 after decoding,
  SVG 256 KB, `theme.json` 1 MB; whole theme folder 32 MB.
- SVG is parsed as XML (`roxmltree`) and must use only an allow-list of SVG
  elements and presentation attributes; no scripts, event attributes,
  `foreignObject`, `style` elements, DTDs/entities, or references other than
  `#fragment`.
- Theme ids are one safe path component: `[a-z0-9-]{1,48}`, not a built-in id,
  not a Windows reserved name (`con`, `nul`, `com1`…). Saving writes to a temp
  file in the verified folder, then renames; it never follows links; it updates
  only a theme the editor itself created or opened from that folder.
- A theme that fails to load falls back to its nearest valid ancestor (ultimately
  `arcanix`), and the error is shown to the user in plain words. Asset errors
  (bad icon, font, image) keep the theme and fall back per asset, also shown.

## Light theme

- Replace the hard-coded `Mode::Dark` with a `mode` token (`"dark" | "light"`).
- `arcanix-light` overrides colours only.
- Contrast test over every built-in theme, with and without system glass, every
  material: primary/secondary text on window, card, control; text on accent;
  `level.*` on card. ≥ 4.5:1 for text, ≥ 3:1 for `level.*` bars. Translucent
  layers are composited over the window colour (the darkest plausible backdrop
  for glass is the `window.veil` colour).

## Editor (new gallery page)

- Left: groups Colours, Typography, Shapes, Motion, Menu, Background. Each group
  has friendly controls (colour picker, sliders, segments) and, at the bottom, the
  full list of its tokens.
- Changed tokens show a dot and a "reset to base" action.
- Right: live preview, the existing gallery pages (including an open radial menu)
  drawn with the edited theme via `iced::widget::themer`, inert to input, scaled
  down.
- Actions: "New theme from…", Save (writes only values that differ from the
  direct parent; empty sections dropped), Import, Export (a folder: `theme.json`
  plus the assets it references, copied with the same checks).

## Order of work

1. Format v2 + loader with `extends`, path and size checks, tests.
2. `mode` token + `arcanix-light` + contrast test.
3. Fonts, icons, backgrounds.
4. Editor.

Each step ships on its own and keeps the existing tests green.
