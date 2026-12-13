# Arcanix localisation

Status: approved 2026-12-13, revised after review (`i18n-review.md`, 15 findings).
Builds on `2026-12-13-arcanix-themes-design.md` (implemented, `2785f14`).

## Goal

Every user-visible string in Arcanix comes from translation files. Russian and
English ship built in; more languages install as folders, like themes. The
language follows the OS and can be switched without a restart. Numbers,
durations and relative times format per language with correct plural forms.

Known limitation outside v1 scope — iced 0.14 lacks an API for accessible names on swatches and icon buttons.

Out of scope for v1: right-to-left layout; fonts shipped in language packs;
editing label ids in the theme editor (it shows translated labels only);
Fluent functions (`NUMBER`, `DATETIME`, custom).

## Scope

- In: `arcanix-gallery` (all pages including Отладка, the editor, the risk dialog,
  the radial menu canvas, window title, icon-only buttons), the settings app
  (`src/main.rs`), library error messages, built-in theme labels.
- Out: `src/bin/orbit-glass.rs` (prototype; excluded from the literal scan too).
- Not translated, ever: brand names (Arcanix, Codex, Claude…), renderer and OS
  data on the debug page, theme/field `key`s, option `value`s, user theme names,
  file paths, widget ids, technical detail strings from the OS, serde or parsers
  (shown after a translated sentence).

## Stack

- `fluent-bundle` 0.16 (non-concurrent `FluentBundle`), `fluent-syntax` 0.12
  (AST checks), `unic-langid` 0.9, `sys-locale` 0.3 (direct dependency, already in
  `Cargo.lock`). No direct `intl-memoizer`.
- `FluentBundle` is neither `Send`, `Sync` nor `Clone`. The `Localiser` lives in
  the UI state (`Gallery`, settings app state), never inside `ArcanixTheme`. The
  theme carries filtered resources (`Arc<FluentResource>`), which are `Send + Sync`.
  Parse each translation file once when loading its theme layer.
  Messages carry tags or bytes, never bundles.
- `t()` returns `String`; widgets take `String`/`IntoFragment`. No `Box::leak`.

## Message ids and arguments

- Kebab-case, namespaced by area: `nav-foundations`, `examples-limits-title`,
  `error-theme-unknown-parent`, `ago-minutes`.
- Whole phrases with arguments (`{ $percent }%`, `сброс через { $time }`), never
  concatenated fragments.
- Plural selection always uses a numeric argument `$n`; the visible number is a
  second argument `$display` formatted by `Localiser::n` from the same rounded
  value. CLDR categories `zero one two few many other` are accepted;
  `intl_pluralrules` (CLDR 37) falls back to English rules for unknown languages.

## Built-in languages

- `ru` and `en`, `include_str!`, one `FluentBundle` per language and scope
  (`app`, `theme`), files added in a fixed order.
- Built-in resources are strict: any parse error, duplicate id, missing reference
  or argument mismatch is a test failure.
- `en` is the final fallback for every id; a required id missing in `en` fails a
  test.

## Language packs

```
languages/<tag>/
  language.json   { "formatVersion": 1, "tag": "de", "name": "Deutsch",
                    "extends": "en", "decimal": ",", "group": " " }
  *.ftl
```

- User packs: `<config>/Arcanix/languages` (`%APPDATA%`, `$XDG_CONFIG_HOME` or
  `~/.config`, same helper as themes).
- `tag`: parsed by `unic-langid`, canonicalised (case, `_` → `-`), must equal the
  folder name after canonicalisation; rejected: `ru`, `en`, `en-XA`, `system`,
  duplicates, Windows reserved names, longer than 35 chars, extensions (`-u-`,
  `-x-`).
- `extends`: another pack or `ru`/`en`; default `en`. Chain ≤ 8, cycles and
  unknown parents are load errors (pack skipped, warning shown); the path of a
  parent is never built from an unchecked `extends`.
- `decimal`/`group` are single characters (group may be U+00A0, U+202F, space,
  `.`, `,`, `'`); default from `extends`, else `.` and `,`.
- Files: reuse `src/theme/files.rs`. Its budget and walker become parameterised
  (`Budget::new(total)`); themes keep 32 MiB. Packs: total 4 MiB, `language.json`
  ≤ 64 KiB, each `.ftl` ≤ 512 KiB, ≤ 64 direct entries including empty files and directories. Skip subdirectories. Unknown files
  in the folder count towards the budget and are ignored. Every component goes
  through `plain`; reads through `read_bounded`.

### Untrusted FTL subset

Packs and theme strings are untrusted. Before `FluentResource::try_new`:
- reject text with placeable nesting deeper than 4 (`{` depth scan that ignores
  string literals), more than 10 000 lines, or any line over 4 KiB;
After parsing, walk the AST (`fluent-syntax`) and drop (with a diagnostic) any
message or term that uses: function calls, numeric literals longer than 12
characters, selectors other than `$variable`, references to messages/terms not
defined in the same pack chain, variables not in the id's declared argument set
(from `en`). Theme strings are stricter: plain text and `$variables` only.

### Runtime behaviour

- Syntax errors: the valid entries of the file load; broken ones are dropped.
- Formatting: if `format_pattern` reports any error (missing value, reference
  cycle, wrong argument), the result is discarded and lookup continues with the
  next source; the diagnostic is recorded once per (file, id).
- Duplicate ids within one pack chain level: first file in name order wins,
  diagnostic for the rest.
- Limit each expanded entry to 16 placeables and 4 KiB of estimated text.
  Check the formatted output against 4 KiB and cap diagnostics at 100 per pack.

## Theme labels

- `Field`, `OptionDef` (options and presets) gain an optional `labelId`. Display
  = translation of `labelId` if found, else the literal `label`. A literal `label`
  is never looked up as an id, so old themes cannot change meaning.
- Patches: setting `label` without `labelId` clears the inherited `labelId`;
  `labelId` without `label` keeps the inherited literal as fallback.
- `formatVersion` stays 2; `labelId` and `strings` are new optional keys, so
  older Arcanix builds reject such themes with a clear error (`deny_unknown_fields`)
  rather than misreading them — accepted.
- `theme.json` gains `"strings": { "<tag>": ["strings/<tag>.ftl", …] }`. Loaded
  results keep ordered layers per theme in the chain, each with its source
  folder (`Sourced`), not a flat map. Theme strings are only consulted for theme
  label ids; they can never override app messages or errors.
- Built-in themes use `labelId` for every field, option and preset; ids live in
  the app's `ru`/`en` (`field-accent`, `preset-accent-sky`…).
- Editor: preview uses the edited patch's strings. Save/Import/Export copy every
  declared `.ftl` of every theme in the exported chain, under the same budget;
  translation warnings are separate from copy failures.
- Colour swatches get a localised tooltip.

## Lookup order

For language chain `L1 → L2 → … → en` (from the selected tag: exact, then
less specific keeping script, e.g. `zh-Hant-TW → zh-Hant → zh`, then each matched pack’s
`extends`, ending with `en` once):

- App message: `app[L1]`, `app[L2]`, …, `app[en]`, then the id itself (and a
  diagnostic).
- Theme label id: for each `Li`: theme layers child → base in `Li`, then `app[Li]`;
  after the chain, the literal `label`.

## Selecting and storing the language

- Stored in `<config>/Arcanix/settings.json` (new file, owned by Arcanix, not the
  menu JSON of the settings app): `{ "language": "system" | "<tag>" }`. Missing
  file or key = `system`. Unknown keys are preserved on write. Written when the
  user changes language; a write error shows a warning and keeps the choice for
  the session.
- `system`: `sys_locale::get_locales()` in order; for each, canonicalise and match
  exact → less specific (keeping script) → base language against available
  packs; never pick a sibling region. Nothing matches or empty list → `en`.
- A selected pack that is unavailable at start: use `system` for the session,
  warn, keep the stored choice (it works again when the pack returns).
- Gallery: switch on the Appearance panel, applies on the next frame. Settings
  app: reads the choice at start. Theme reset does not touch language. The
  settings app translates the default menu name only when creating a new menu;
  saved names are user data.
- Window titles use iced's dynamic `title`; canvases (radial menu, glass cache
  keys) include the language tag in their cache key; the menu tree stores ids.
- Changing language keeps the selected sector, focus, drafts and open errors
  (errors are typed, re-rendered in the new language).

## Formatting

`Localiser`:
- `t(id, args) -> String`
- `n(value: f64, decimals: u8) -> String` — Latin digits, groups of three, sign,
  round half away from zero before grouping (so `999.96` → `1 000,0`), separators
  from the pack metadata; `ru` uses U+00A0 for grouping and `,` decimal.
- `duration(d) -> String` — largest two non-zero units of d/h/min (`19d 8h`,
  `5 ч 35 мин`); under a minute → `< 1 min`.
- `ago(d) -> String` — `< 1 мин назад`, minutes up to 59, hours up to 23, then days.
- `until(d) -> String` — `через 25 мин`, same thresholds.
Acceptance values: ru/en plurals for 0, 1, 2, 5, 11–14, 21, 22, 25, 101, 111 and
1.5; negative grouped number; rounding across a thousand.

## Errors

One enum `Diagnostic { kind: DiagKind, args: Vec<(&'static str, String)>, detail: Option<String> }`
in `src/theme`; library code returns it instead of strings; `kind` maps to a
message id. Tests assert `kind` and args. Raw OS/serde/parser text goes into
`detail`, shown after the translated sentence. The theme editor, library
warnings and settings app keep `Diagnostic`s, not rendered text.

## Fonts

Built-in languages are guaranteed by the bundled Medeo Sans (Cyrillic, Latin,
U+00A0, U+202F present). Other scripts rely on system fonts through
`advanced-shaping`; the language picker shows each pack's self-name plus its tag
so it stays identifiable when glyphs are missing. Tests load font bytes
explicitly.

## Checks

- **Literal scan** (`tests/no_ui_literals.rs`, dev-dependency `syn` with `full`,
  `visit`): parse every `.rs` under `src` except `src/bin/orbit-glass.rs` and
  `#[cfg(test)]` modules; walk macro token streams (`row!`, `column!`, `format!`,
  …); fail on string literals (incl. raw strings and text parts of format
  strings) containing letters, unless the literal is a known id
  (`[a-z0-9]+(-[a-z0-9]+)+` and present in `en.ftl`), a style/token key
  (`text.*`, `level.*`, `font.*`, …), a brand or technical allow-list entry, or
  marked `// i18n-ignore: <reason>`. Self-test covers an English word, Cyrillic,
  raw and escaped strings, nested macros, mixed format strings, an allowed id
  and a comment.
- **Coverage**: ids referenced in code (`t("…")` calls, label tables, `DiagKind`
  mapping) must exist in `en`; `ru` and `en` must have the same id set and the
  same argument set per id across all variants and attributes. Built-in themes
  after inheritance: every `labelId` of fields, options and presets exists in
  both.
- **Pseudo-locale `en-XA`** (tests only): derived from `en` output once per
  message, letters lengthened by 40 % (rounded up) and wrapped in `[!! !!]`;
  arguments untouched; isolation marks stay on. With fixed settings and an empty
  config dir, at 1100×700 and 1280×800, for nav items, buttons, each segment,
  the dialog and the editor preview: the natural text width (same font and size,
  measured with iced's paragraph) must fit the container's available width minus
  icons and padding; where wrapping is intended (examples time column), measure
  height at that width instead. A deliberately narrow fixture must be detected.

## Order of work

1. Contracts: `Diagnostic`, settings file, `labelId`/`strings` format, scope.
2. `Localiser` with built-in `ru`/`en`, formatting, OS detection, language switch
   on the Appearance panel; one page (Основы) translated end to end; coverage test.
3. All other gallery pages, the settings app, built-in theme labels, window
   titles, tooltips; literal scan tightened to fail; en-XA overflow test.
4. Language packs from folders (parameterised budget, untrusted subset); then
   theme `strings`, editor preview, import/export of translations.
