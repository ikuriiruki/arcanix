# Arcanix themes — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Themes become folders that `extends` a base and store only differences; Arcanix ships a light theme; themes bring fonts, icons and backgrounds; the gallery gets a live theme editor.

Spec steps: 1 = Tasks 1–3, 2 = Task 4, 3 = Tasks 5–7, 4 = Tasks 8–9. Each step ships on its own.

**Architecture:** `parse()` is split into deserialise + `check(ThemeFile)`. A derived theme is a `ThemePatch` (partial tokens, `FieldPatch`es, asset maps) merged onto its flattened parent by `merge()`; the result passes the same `check()`. Patches may only touch *free* tokens, so option bundles and setting bindings keep working. Every asset is a `Sourced<T>` that remembers the declaring theme's folder. Files are read once through `read_bounded()` under a per-theme `Budget`. A `Library` resolves `extends` chains with cycle detection and falls back to the nearest valid ancestor.

**Tech Stack:** Rust, iced 0.14, serde/serde_json; promote `roxmltree` and `ttf-parser` (already in `Cargo.lock` via iced) to direct dependencies; `tempfile` (already a dependency) for tests; enable iced feature `image`.

**Spec:** `docs/superpowers/specs/2026-12-13-arcanix-themes-design.md`

## Global Constraints

- Work in `E:\Orca\Workspaces\DualBootHelper\arcanix-theme\iced-demo`.
- Test command: `cargo test --release --target-dir target/test --lib <one filter>` for focused runs (cargo takes one positional filter), `cargo test --release --target-dir target/test` for the full suite. `target/release` may be locked by the user's running gallery.
- Themes are data only. No `Color::`/`Font::` outside `src/theme` (`tests/no_raw_styles.rs`).
- Theme id: `^[a-z0-9-]{1,48}$`, not in `BUILTIN`, not a Windows reserved name (`con prn aux nul com1-9 lpt1-9`).
- Limits: font 4 MB, image 8 MB and ≤ 4096×4096 decoded, SVG 256 KB, `theme.json` 1 MB, whole theme 32 MB.
- Paths: relative, inside the declaring theme's folder, regular files only, no symlink/junction escapes.
- User themes: `%APPDATA%/Arcanix/themes` (Windows), `$XDG_CONFIG_HOME/arcanix/themes` or `~/.config/arcanix/themes` (Linux).
- Theme load failure → nearest valid ancestor + plain-words error. Asset failure → keep theme, fall back per asset, error shown.
- Resolution precedence: base tokens → ancestors' free tokens in chain order → option bundles of current settings → setting values.

## Review Focus

- `extends` cycle or self-extends → error naming the chain, fallback, no hang.
- Patch overriding a bundle-owned token (`radius.control` owned by `roundness`) or a setting-bound one (`accent`) → rejected with "change it through field <key>".
- Theme id `../x`, `CON`, `Arcanix` (case), `arcanix-light` → rejected on load and on save.
- Theme folder whose assets together exceed 32 MB in many small files → rejected by the budget.
- SVG with `<style>`, `xlink:href="data:…"`, `<!DOCTYPE>` or a namespaced `<html:script>` → rejected by the XML allow-list.

---

## Step 1: Format and loader

### Task 1: `check()`, `FieldPatch`, `ThemePatch`, `merge()`

**Files:**
- Modify: `src/theme/mod.rs` (split `parse`, new types, `pub` accessors), `src/theme/default.json` (`"formatVersion": 2`)
- Test: `src/theme/tests.rs`

**Interfaces:**
- Produces:
  - `pub fn check(f: ThemeFile) -> Result<ThemeFile, String>` — everything `parse()` checks after deserialising, including option-bundle owner checks (`mod.rs:292-314`). `parse(json)` = deserialise + `check`. `formatVersion` must be 2; `extends` must be `None` for a full file.
  - `ThemeFile`: add `#[serde(default)] pub extends: Option<String>`; add `Serialize` to `ThemeFile`, `Field`, `OptionDef`; public read accessors `id()`, `name()`, `fields()`, `tokens()`; `Field::kind()`, `Field::bounds() -> (Option<f64>, Option<f64>, Option<f64>)`. Make `schema()` `pub fn base() -> &'static ThemeFile`.
  - `pub fn free(base: &ThemeFile, token: &str) -> Result<(), String>` — `Err("change it through field <key>")` if any option bundle owns the token or its base value is `{"setting": …}`.
  - ```rust
    #[derive(Clone, Debug, Default, Deserialize, Serialize)] #[serde(rename_all = "camelCase", deny_unknown_fields)]
    pub struct FieldPatch { pub key: String, pub label: Option<String>, pub default: Option<Value>,
        pub presets: Option<Vec<OptionDef>>,            // Some(vec![]) clears
        pub options: Option<BTreeMap<String, OptionPatch>> }
    #[derive(Clone, Debug, Default, Deserialize, Serialize)] #[serde(deny_unknown_fields)]
    pub struct OptionPatch { pub label: Option<String>, pub tokens: Option<ThemeSettings> }
    #[derive(Clone, Debug, Deserialize, Serialize)] #[serde(rename_all = "camelCase", deny_unknown_fields)]
    pub struct ThemePatch { pub format_version: u32, pub id: String, pub name: String, pub extends: String,
        #[serde(default)] pub tokens: ThemeSettings,       // through unique_tokens
        #[serde(default)] pub fields: Vec<FieldPatch>,     // new fields: full Field under `define`
        #[serde(default)] pub define: Vec<Field>,
        #[serde(default)] pub fonts: BTreeMap<String, String>,
        #[serde(default)] pub icons: BTreeMap<String, String>,
        #[serde(default)] pub backgrounds: BTreeMap<String, Background> }  // Background lands in Task 7; until then an empty placeholder enum is fine
    ```
  - `pub fn valid_id(id: &str) -> Result<(), String>` (Global Constraints rule).
  - `pub fn merge(parent: &ThemeFile, patch: &ThemePatch) -> Result<ThemeFile, String>` — before merging: version 2, `valid_id`, non-empty name, no duplicate `fields` keys or `define` keys, each token exists in the parent and is `free`. Then: tokens override; `FieldPatch` applied to the existing field (unknown key → error); option bundle tokens replaced per value (keys must already be owned by that field); `define` appended (key must be new); `settingsVersion` inherited. Result through `check()`.

- [ ] **Step 1: Failing tests** (`src/theme/tests.rs`; build patches with `serde_json::json!` → `from_value`):
  - `merge_overrides_free_token` — `menu.ring` 72 → merged token 72, token count equals base, id `x`.
  - `merge_rejects_unknown_mistyped_and_bound` — `nope` → err contains `nope`; `menu.ring: "big"` → err; `accent: "#FF0000"` → err contains `through field accent`; `radius.control` → err contains `through field roundness`.
  - `merge_field_patch` — accent `presets: [{value:"#FF0000",label:"Red"}]`, `default:"#FF0000"` → one preset, field count unchanged; `presets: []` → zero presets; `roundness.options.soft.tokens["radius.control"] = 3` → `ArcanixTheme::from_file(merged).n("radius.control") == 3.` with roundness soft.
  - `merge_keeps_bounds` — FieldPatch on `darkening` with `default: 200` → err (outside `max: 95`).
  - `merge_rejects_bad_ids` — `""`, `"../x"`, `"CON"`, `"Arcanix"`, `"arcanix"` → err.
  - `full_file_must_not_extend` — take `DEFAULT_JSON` as `Value`, insert `"extends": "arcanix"`, `parse` → err; and with `formatVersion` 1 → err.
- [ ] **Step 2: Run** `cargo test --release --target-dir target/test --lib merge_` — compile errors.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** the full suite — all pass.
- [ ] **Step 5: Commit** `theme: format v2, patches and merge`

### Task 2: Bounded reads, budget, safe paths

**Files:**
- Create: `src/theme/files.rs` (`mod files; pub use files::*;`)
- Test: `src/theme/tests.rs`

**Interfaces:**
- Produces:
  - Constants `FONT_LIMIT = 4 << 20`, `IMAGE_LIMIT = 8 << 20`, `SVG_LIMIT = 256 << 10`, `THEME_LIMIT = 1 << 20`, `TOTAL_LIMIT = 32 << 20`, `IMAGE_SIDE = 4096`.
  - `pub struct Budget(u64)` with `Budget::new()`; `pub fn read_bounded(folder: &Path, rel: &str, limit: u64, budget: &mut Budget) -> Result<Vec<u8>, String>` — reject empty, absolute, drive/UNC prefixes, any `..`/root component; open once; from the open handle require a regular file and a final path (canonicalised) under the canonical folder; read with `take(limit + 1)`; error if over `limit` or over the remaining budget. Errors name `rel`.
  - `#[derive(Clone, Debug)] pub struct Sourced<T> { pub folder: PathBuf, pub value: T }`.
- [ ] **Step 1: Failing tests** with `tempfile::tempdir()`:
  - `read_inside_ok` — `icons/ok.svg` (10 bytes) reads.
  - `read_rejects_escapes` — `../outside.svg`, `/etc/passwd`, `C:\x.svg`, `\\\\server\\x`, `""`, `icons/../../outside.svg` → err.
  - `read_rejects_symlink_escape` — `#[cfg(unix)]` symlink / `#[cfg(windows)]` `std::os::windows::fs::symlink_file` (skip test if creation fails with permission error) pointing outside → err.
  - `read_limits` — file of 6 bytes with limit 5 → err; 40 files of 1 MB with `Budget::new()` → err once total passes 32 MB.
- [ ] **Step 2: Run** `cargo test --release --target-dir target/test --lib read_` — fails.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** the full suite.
- [ ] **Step 5: Commit** `theme: bounded theme file reads`

### Task 3: `Library`

**Files:**
- Create: `src/theme/library.rs`
- Test: `src/theme/tests.rs`

**Interfaces:**
- Consumes: `ThemePatch`, `merge`, `valid_id`, `read_bounded`, `Budget`, `Sourced` (Tasks 1–2).
- Produces:
  - `pub const BUILTIN: [&str; 2] = ["arcanix", "arcanix-light"];` (light registered in Task 4; until then only `arcanix` is loadable).
  - `pub fn user_dir() -> Option<PathBuf>`.
  - `pub struct Library { entries: BTreeMap<String, Entry> }` where `Entry { folder: Option<PathBuf>, patch: ThemePatch }`; `Clone`.
  - `pub fn Library::scan(dirs: &[PathBuf]) -> (Library, Vec<String>)` — per subfolder: `theme.json` via `read_bounded(.., THEME_LIMIT, ..)`, id must equal the folder name (case-sensitive) and pass `valid_id`; duplicates and built-ins rejected; symlinked theme folders skipped with an error.
  - `pub fn Library::ids(&self) -> Vec<&str>` — built-ins first, then sorted.
  - `pub fn Library::folder(&self, id: &str) -> Option<&Path>`.
  - `pub fn Library::load(&self, id: &str) -> Loaded` where `pub struct Loaded { pub file: ThemeFile, pub assets: Assets, pub errors: Vec<String> }` and `pub struct Assets { pub fonts: BTreeMap<String, Sourced<String>>, pub icons: BTreeMap<String, Sourced<String>>, pub backgrounds: BTreeMap<String, Sourced<Background>> }` — walk up recording visited ids (repeat → `"cycle a → b → a"`), merge top-down, each asset entry tagged with its declaring folder, children override per key. On failure: nearest ancestor that merges, with the error. Unknown id → `arcanix` + error.
  - `ArcanixTheme::from_loaded(l: &Loaded, s: ThemeSettings) -> Result<ArcanixTheme, String>` — stores `Assets`; Tasks 5–7 read them.
- [ ] **Step 1: Failing tests** (tempdir):
  - `library_resolves_chain` — `a` extends `arcanix` (`menu.ring` 72), `b` extends `a` (`menu.arc` 90) → `load("b")` has both, no errors.
  - `library_falls_back` — `c` extends `missing` → id `arcanix`, error mentions `missing`; `d`↔`e` cycle → `arcanix`, error contains `→`; `f` extends `a` with `menu.ring: "big"` → id `a`; `load("zzz")` → `arcanix`.
  - `library_rejects_bad_folders` — folder `arcanix`, folder `X` with id `x`, folder `y` with id `z` → three errors, none loadable.
  - `library_assets_keep_folder` — `a` declares icon `timer` → `icons/t.svg`, `b` extends `a` → `load("b").assets.icons["timer"].folder` is `a`'s folder.
- [ ] **Step 2: Run** `cargo test --release --target-dir target/test --lib library_` — fails.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** the full suite.
- [ ] **Step 5: Commit** `theme: library with extends chains`

## Step 2: Light theme

### Task 4: `mode` token, `arcanix-light`, real contrast test

**Files:**
- Modify: `src/theme/default.json` (`"mode": "dark"`), `src/theme/mod.rs` (`validate`: `mode` ∈ `dark|light`; `pub fn over(top: Color, base: Color) -> Color`; `ArcanixTheme::light()`), `src/theme/catalog.rs:129` (`Base::mode` from token), `src/theme/library.rs` (register built-in `light.json`)
- Create: `src/theme/light.json` (patch, `include_str!`)
- Modify: `src/bin/arcanix-gallery/main.rs` — `--theme <id>` argument picks the start theme (independent of `--diagnose-theme`, which keeps replacing it)
- Test: `src/theme/tests.rs`

`light.json` changes `mode` and free colour tokens only (`window.*`, `surface.*`, `line`, `text.*`, `menu.sector/hover/pressed/selected`, `controls.segment_track`, `level.*` as needed); white tints become black tints of similar strength. The accent default/presets change through a `FieldPatch` on `accent` (accent is setting-bound).

- [ ] **Step 1: Failing tests:**
  - `light_theme_loads` — `Library::scan(&[]).0.load("arcanix-light")` no errors; `light()`; `Base::mode == Mode::Light`.
  - `builtin_contrast` — for each `BUILTIN` id × `set_dwm_ok(false|true)` × material `acrylic|mica|solid` × every accent preset: `bg = over(t.backdrop(), t.c("window.veil"))`; `card = over(t.c("surface.card"), bg)`; `control = over(t.c("surface.control"), bg)`; assert `contrast ≥ 4.5` for `text.primary`, `text.secondary` on `bg`, `card`, `control`; `on_accent(accent)` on `accent`; `≥ 3.0` for `level.ok|warn|critical` on `card`. Message names theme, dwm, material, pair.
- [ ] **Step 2: Run** `cargo test --release --target-dir target/test --lib contrast` and `--lib light_` — fail.
- [ ] **Step 3: Implement**; tune colours until both pass (dark theme included — fix it too if it fails).
- [ ] **Step 4: Run** the full suite; build the gallery; launch with `--theme arcanix-light`, capture every page, check by eye.
- [ ] **Step 5: Commit** `theme: mode token and arcanix-light`

## Step 3: Fonts, icons, backgrounds

### Task 5: Fonts by role

**Files:** `Cargo.toml` (`ttf-parser` direct dep, same version as `Cargo.lock`), `src/theme/mod.rs` (`validate("font.family")` accepts any non-empty string ≤ 64), `src/theme/catalog.rs:145-154`, `src/theme/fonts.rs` (new), `src/bin/arcanix-gallery/main.rs`, tests.

**Interfaces:**
- Produces:
  - `pub struct ThemeFonts { pub bytes: Vec<Vec<u8>>, pub families: BTreeMap<String, String> /* role → family */ , pub errors: Vec<String> }`
  - `pub fn load_fonts(a: &Assets, budget: &mut Budget) -> ThemeFonts` — for each role (`display title strong body caption`, `*` = all not otherwise set): `read_bounded(.., FONT_LIMIT, ..)`, parse with `ttf_parser::Face::parse`, take the typographic family (name id 16, else 1); failure → error naming file, role keeps the parent's family.
  - `ArcanixTheme::font(role)` uses `families[role]`, else token `font.family`. Family names live in a `ThemeFonts`-owned `Arc<str>` set held by the theme; `Font::with_name` gets `&'static str` from a bounded interner (`OnceLock<Mutex<Vec<&'static str>>>`, cap 64 entries, beyond that → base family + error). No unbounded leaking.
  - Gallery: on theme change, `Task::batch(bytes.map(iced::font::load))` and apply the theme in the completion message; until then the old theme stays.
- [ ] **Step 1: Failing tests:** `font_role_from_file` (Medeo Sans file from `assets/` copied into a temp theme as `body` → `font("body").family == Family::Name(<parsed name>)`, others unchanged); `font_bad_file_falls_back` (random bytes → error naming file, family = parent's); `font_over_limit` (5 MB → error).
- [ ] **Step 2: Run** `--lib font_` — fails.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** the full suite.
- [ ] **Step 5: Commit** `theme: fonts by role`

### Task 6: Icons with an XML allow-list

**Files:** `Cargo.toml` (`roxmltree` direct dep), `src/theme/catalog.rs` (`Icon::name`, `Icon::from_name`, `icons()`), `src/theme/svg_check.rs` (new), tests.

**Interfaces:**
- Produces:
  - `pub fn Icon::name(self) -> &'static str` (kebab-case) and `pub fn Icon::from_name(&str) -> Option<Icon>`; both derived from `Icon::ALL`, so new variants cannot go out of range (`icons()` indexes by position in `ALL`).
  - `pub fn safe_svg(bytes: &[u8]) -> Result<(), String>` — UTF-8, no `<!DOCTYPE` (reject before parsing), parse with `roxmltree` (`ParsingOptions { allow_dtd: false, .. }`); every element in the SVG namespace and in the allow-list `svg g path circle ellipse line polyline polygon rect defs title desc linearGradient radialGradient stop clipPath mask use`; attributes from an allow-list of geometry/presentation names (`d x y x1 y1 x2 y2 cx cy r rx ry width height viewBox fill stroke stroke-width stroke-linecap stroke-linejoin stroke-opacity fill-opacity opacity transform points offset stop-color stop-opacity id class clip-path mask gradientUnits gradientTransform xmlns`); `href`/`xlink:href` only `#…`; any attribute value containing `url(` must be `url(#…)`.
  - `icons(stroke: f32, overrides: &[(Icon, Vec<u8>)]) -> Arc<Vec<svg::Handle>>` — cache only the no-override case.
- [ ] **Step 1: Failing tests:** `safe_svg_rejects` (`<script>`, `onload=`, `<foreignObject>`, `<style>`, `href="https://x"`, `xlink:href="data:…"`, `<!DOCTYPE svg [<!ENTITY …>]>`, `<html:script xmlns:html=…>`, non-UTF-8 bytes); `safe_svg_accepts_lucide` (every entry of `ICONS`); `icon_names_roundtrip` (`from_name(name(i)) == Some(i)` for all `ALL`); `icon_override_falls_back` (bad SVG for `timer` → built-in handle, error mentions `timer`).
- [ ] **Step 2: Run** `--lib svg` and `--lib icon_` — fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** the full suite.
- [ ] **Step 5: Commit** `theme: icon overrides with svg allow-list`

### Task 7: Backgrounds including images

**Files:** `Cargo.toml` (add iced feature `"image"`), `src/theme/mod.rs` (`Background`), `src/theme/default.json` (`backgrounds.example`), `src/theme/catalog.rs` (card surfaces read `backgrounds.card`), `src/theme/widget.rs` (`backdrop()`), `src/bin/arcanix-gallery/examples.rs`, `src/bin/arcanix-gallery/main.rs` (window root), tests.

**Interfaces:**
- Produces:
  ```rust
  #[derive(Clone, Debug, Deserialize, Serialize, PartialEq)] #[serde(tag = "type", rename_all = "lowercase", deny_unknown_fields)]
  pub enum Background { Solid { color: String }, Washes { base: String, layers: Vec<(f32, String)> }, Image { path: String, fit: Fit } }
  #[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)] #[serde(rename_all = "lowercase")]
  pub enum Fit { Cover, Contain }   // → iced::ContentFit::Cover / Contain
  ```
  Keys `window`, `card`, `example` only; hex colours; ≤ 6 layers; images read through `read_bounded(.., IMAGE_LIMIT, ..)`, decoded dimensions checked against `IMAGE_SIDE` (decode header with `image::ImageReader::with_guessed_format().into_dimensions()` via iced's re-export if present, else add `image` with the same version/features as `Cargo.lock`), handed to `iced::widget::image::Handle::from_bytes`.
  - `pub fn backdrop<'a, M: 'a>(t: &ArcanixTheme, key: &str, content: El<'a, M>) -> El<'a, M>` — nested containers for solid/washes (never `stack`, it collapses in scrollables); for images, a `stack` whose first layer is `content` (sizes the stack) and image below via `iced::widget::stack![image.width(Fill).height(Fill).content_fit(..), content]` with the content first in layout order guaranteed by wrapping the image in `iced::widget::float`/`opaque` as needed — verify in the examples page.
- [ ] **Step 1: Failing tests:** `background_parses_all_kinds`; `background_rejects_bad_input` (bad hex, 7 layers, `../img.png`, unknown key, 5000×10 PNG); `base_example_matches_gallery` (base `example` = Washes base `#141a33`, layers `(3.14,#5a2ea6) (-2.2,#c2561c) (0.6,#2f56c8)`).
- [ ] **Step 2: Run** `--lib background` — fails.
- [ ] **Step 3: Implement**; `examples.rs` uses `backdrop(t, "example", ..)` instead of literals.
- [ ] **Step 4: Run** the full suite; build; capture the examples page — identical to before; then with a temp theme using an image `example` background.
- [ ] **Step 5: Commit** `theme: backgrounds with images`

## Step 4: Editor

### Task 8: Navigation list and editor state

**Files:**
- Modify: `src/bin/arcanix-gallery/main.rs` — replace `PAGES` + the icon array (`main.rs:441-454`) with one `const PAGES: [(&str, Icon); 7]`, editor at index 5, `Отладка` at 6; replace every literal page index (`debug.rs`, default route, `tests.rs`) with named constants `PAGE_EDITOR`, `PAGE_DEBUG`. `Gallery` gains `library: Library`, `editor: editor::State`.
- Create: `src/bin/arcanix-gallery/editor.rs`
- Test: `src/bin/arcanix-gallery/tests.rs`

**Interfaces:**
- Consumes: `Library`, `ThemePatch`, `FieldPatch`, `merge`, `free`, `valid_id`, `user_dir`, `BUILTIN`, `base()`.
- Produces:
  ```rust
  pub struct State { pub patch: ThemePatch, pub origin: Option<PathBuf> /* folder it was opened from */, pub group: Group, pub preview: Preview, pub error: Option<String>, pub dir: Option<PathBuf> }
  #[derive(Clone, Copy, PartialEq, Debug)] pub enum Group { Colors, Type, Shapes, Motion, Menu, Background }
  #[derive(Clone, Copy, PartialEq, Debug)] pub enum Preview { Foundations, Controls, Menu, Examples }
  #[derive(Clone, Debug)] pub enum Action { New(String), Open(String), Pick(Group), Show(Preview), Set(String, Value), Reset(String), Field(FieldPatch), Background(String, Option<Background>), Id(String), Name(String), Save, Import(String), Export(String) }
  impl State {
      pub fn update(&mut self, a: Action, lib: &mut Library);       // Save/Import rescan into *lib
      pub fn theme(&self, lib: &Library) -> Result<ArcanixTheme, String>;
      pub fn changed(&self, token: &str) -> bool;
      pub fn group_of(token: &str) -> Group;                          // colour value → Colors; font.* → Type; menu.* → Menu; motion.* → Motion; else Shapes
      pub fn diff(&self, lib: &Library) -> ThemePatch;                // drop values equal to the direct parent, drop empty sections
  }
  ```
  `Set` on a non-free token or one whose `merge` fails keeps the old value and sets `error`. `Save`: `valid_id`; target `dir/<id>`; if it exists and `origin != Some(it)` → refuse; refuse if the folder or `theme.json` is a link; write `diff()` pretty JSON to a temp file in that folder, then rename; then `*lib = Library::scan(..).0`. `Export(path)`: create a new folder at `path` (must not exist), write `diff()` and copy referenced assets through `read_bounded`. `Import(path)`: read a theme folder with the same checks as `scan`, copy into `dir/<id>` like Save.
- [ ] **Step 1: Failing tests:**
  - `every_section_builds_view` (existing) still passes with 7 pages; `nav_icons_match_pages` (`PAGES.len() == 7`, debug page index is `PAGE_DEBUG`).
  - `editor_set_and_reset`; `editor_rejects_bad_and_bound` (`menu.ring: "big"`, `accent` → error, unchanged).
  - `editor_diff_drops_equal` (Set `menu.ring` to the base value → `diff().tokens` empty).
  - `editor_save_writes_diff_only` (temp `dir`, one token → file has `extends` + one token); `editor_save_refuses` (`arcanix`, `CON`, `../x`, existing folder not opened by the editor, folder that is a symlink).
  - `editor_export_import_roundtrip` (theme with an icon → export folder → import under new id → `load` yields the same tokens and icon bytes).
  - `group_of_covers_every_token` (each of Colors/Type/Shapes/Motion/Menu gets ≥ 1 base token).
- [ ] **Step 2: Run** `--lib editor_` — fails.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** the full suite.
- [ ] **Step 5: Commit** `gallery: theme editor state and page list`

### Task 9: Editor view with isolated preview

**Files:** `src/bin/arcanix-gallery/editor.rs` (`view`), `main.rs`, `controls.rs`, `examples.rs`, `menu.rs` (pages take `&ArcanixTheme` plus the state they read instead of `&self`, so they can render with another theme).

Layout:
- Top bar: `Open`/`New from` picker (`Library::ids()`), id and name inputs, Save, Import, Export (path fields), error line in `level.critical`.
- Left, 340 wide: group `segments`; friendly controls — colours: swatch + `#RRGGBB[AA]` input with alpha; numbers: `slider` with the owning field's min/max/step, else 0…2× base with step 1 (0.1 for values < 10); enums: `segments`; Background group: per key kind picker (solid/washes/image), wash layers (angle slider, colour), image path, fit, reset. Below: "Все токены" — name, value, dot when changed, reset; bundle-owned and setting-bound tokens are shown read-only with the owning field's name.
- Right: `Preview` segments; the chosen page built with the edited theme and wrapped in `iced::widget::themer(edited_theme, page)` with explicit text colour and background, inside `layer(.., inert = true)` (no input reaches it), scaled to fit with a fixed 0.75 scale via the page's own sizing (iced 0.14 has no transform widget; use a narrower container and let pages reflow). The Menu preview shows the radial menu with a branch open (`menu::Wheel` preset with `selected` on a node with children).

- [ ] **Step 1: Failing tests:** `editor_view_every_group_and_preview` — on `PAGE_EDITOR`, for each `Group` × `Preview`, `view()` builds; `editor_preview_uses_edited_theme` — after `Set("menu.ring", 72)`, the preview page's theme (`State::theme`) has `n("menu.ring") == 72.` and the gallery's own theme still the base value; `editor_preview_is_inert` — a click event routed through the preview layer produces no `Msg`.
- [ ] **Step 2: Run** `--lib editor_` — fails.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** the full suite; build release; capture the editor with a changed accent and `menu.ring` on the Menu preview; both visible, gallery chrome unchanged.
- [ ] **Step 5: Commit** `gallery: theme editor page`
