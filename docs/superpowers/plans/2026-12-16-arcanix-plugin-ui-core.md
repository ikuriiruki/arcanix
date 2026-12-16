# Arcanix plugin UI — core (package, compiler, check, preview) Implementation Plan

> **For agentic workers:** Run tasks 1–10 in order, one at a time. Read Global Constraints and the Interfaces of your task and its prerequisites. Each task has a fresh implementation worker, a commit, and a fresh independent review before the next task. Resolve review findings and re-run the checks before moving on.

**Goal:** A plugin package with XML UI files, FTL strings and JSON fixtures is loaded, compiled, checked by `arcanix-check`, and rendered by a standalone `arcanix-preview` in both themes and ru/en/en-XA. The «Лимиты агентов» reference is rebuilt as a package and matches the gallery.

**Architecture:** New library module `src/plugin_ui/` with a pipeline: package files → bounded XML → typed template IR (registry-checked, expressions compiled once) → `View` (plain `Send` tree produced off the UI thread under a whole-render budget) → iced elements built with `ArcanixTheme` + `Localiser` on the UI thread. Local state and handlers run in the model; effects (`action`, `open`) are produced as values and, in this plan, only recorded by the preview. Two binaries use the same compiler: `arcanix-check` and `arcanix-preview`.

**Tech Stack:** Rust 2024, iced 0.14, roxmltree 0.21 (existing), fluent-bundle 0.16 (existing); only new direct dependencies: `toml = "0.9"` (Task 2), `minijinja = { version = "=2.24.0", default-features = false, features = ["fuel", "unstable_machinery"] }` (Task 4; pin the AST API; enable `serde` if needed for value conversion; never `builtins`, `debug`, `loader`, `macros`, `multi_template`). Update the lockfile with the corresponding dependency.

**Spec:** `docs/superpowers/specs/2026-12-13-arcanix-plugin-ui-design.md` (phases 1–2 of «Order of work»).

**Out of scope (separate plan once shell code exists):** Shell spec amendment (lives in `razorbill`), tray adapter and Windows/Wayland popup spikes, `iced::daemon` multi-window, trusted frame in real windows, scheduler, RPC/snapshots, effect execution, forms/`secret`/`bind-value="settings.*"`, plugin theme variants, third-party translations, `grid`, `tabs`. The registry reserves these names so markup using them fails with a «not available in format 1.0 preview» diagnostic, not «unknown element».

## Global Constraints

- Commands and `src/`, `tests/`, `plugins/` paths are relative to `iced-demo/`; `docs/` is relative to the repository root. Set `CARGO_TARGET_DIR=target/test` in the shell to isolate builds from the running gallery; never kill it. After **each** task and fix run `cargo fmt --check` and `cargo test --release` (targeted RED/GREEN tests are additional). Baseline: 122 passed; do not reduce the count, skip tests or weaken either scanner. Only headless tiny-skia visual checks. Record platform differences.
- Stay on `feat/plugin-ui-core` from `main`; no bare stash, use a WIP commit if necessary. No personal e-mail in commits; finish messages with the implementing model's `Co-Authored-By:` trailer. Stop for owner input on spec/product/security changes, a spike that invalidates Task 8 selection, another dependency, or a test still failing after two fixes.
- Syntax: valid XML only. Attribute prefixes `expr-`, `on-`, `bind-`, `prop-` are reserved; a property is literal **or** `expr-`, never both. Roots: `<window format="1" kind="popup|window|settings">`, `<component format="1" name="…" props="name:type, …">`.
- Manifest `[ui] format = "1.0"`; root `format="1"`. Unsupported major or newer minor → load error. Unknown element/attribute names → errors.
- Rejected: namespaces, DTD, processing instructions, entities other than the XML five, `if` and `for` on one node, `for` without `key`.
- Limits (constants in `src/plugin_ui/limits.rs`): UI file 256 KiB, ≤ 64 UI files, UI total 2 MiB, XML ≤ 20 000 nodes, depth ≤ 32, ≤ 64 attributes per element, attribute ≤ 4 KiB, expression ≤ 1 KiB source and AST depth ≤ 32, data JSON depth ≤ 16 / array ≤ 1 000 / string or key ≤ 4 KiB / ≤ 20 000 keys / total ≤ 512 KiB, render budget 200 000 units, expanded nodes ≤ 5 000, expanded depth ≤ 64, output text ≤ 256 KiB including localisation, decoded image pixels per package ≤ 8 Mpx. Use `theme::read_bounded` with one `theme::Budget::limited(PACKAGE_LIMIT)` (`PACKAGE_LIMIT = 8 MiB`) for the whole package. Bound directory enumeration (≤ 1 024 entries in total, ≤ 64 language tags) and use checked arithmetic throughout.
- Scopes: `data`, `local`, `settings`, `props`, loop variables, `theme` (mode, accent, levels). No shadowing: a loop variable or prop named like a root is an error. `settings.has('<field>')` is the only way to ask about a secret.
- minijinja: one long-lived `Environment::empty()`, `UndefinedBehavior::Strict`, fuel enabled, only our filters `percent`, `level`, `sort`, `round`, `default`, `length`. Localised formatting is done by elements, never filters.
- Diagnostics: new stable CLI code `ui-<name>` → `DiagKind` with id `error-ui-<name>` and messages in both `src/i18n/en.ftl` and `ru.ftl` in the same commit. Reuse existing file errors (e.g. `FileEscape` → `file-escape`, FTL `error-file-escape`); never expose parser excerpts, secret values or arbitrary exception details. Preserve source ranges through all stages.
- Forbidden in the registry: Warning/Dialog/Scrim surfaces, `Icon::Warning`, confirm button styles. Theme icons allowed in templates: an explicit allow-list (all `Icon::ALL` except `Warning`).
- Data never becomes markup, a path, an icon id outside the allow-list, or SVG.
- Keep `tests/no_raw_styles.rs` and `tests/no_ui_literals.rs` green. Exempt only genuinely technical literals at the declaration site, never a module or whole class of literals. Run `cargo fmt` before the checks. Interfaces below describe contracts, not exhaustive field lists: include module wiring, relevant tests, source metadata, bilingual strings and diagnostics at the step that first needs them. No task may rely on later code to pass.

## Review Focus

- A row is removed from `data.accounts` while it is selected, or two rows swap order → selection follows the key (next row, else none); no widget state is reused for the wrong row (Task 8 test `selection_follows_key`).
- `data` lacks a path a template uses (`a.plan` missing on one account), or the first snapshot has not arrived → that node shows the plugin error state / skeletons, the preview stays responsive, other windows unaffected (Task 6 `missing_path_is_error_state`, Task 9 `no_snapshot_shows_skeletons`).
- Expression `data.accounts | sort('name')` over 1 000 items inside a nested `for` of 1 000 → budget exhausted, error state, render returns in < 1 s (Task 6 `budget_stops_quadratic_loop`).
- Long translated text (en-XA) and long plugin names in `detail` rows → wraps/truncates inside the row bounds, no row height explosion (Task 10 `pseudo_fits_reference`).
- Handler `local.sort = 'bogus'` against `local-types` `"remaining|used"`, or an effect after a failing assignment → whole handler rolled back, no effect produced (Task 8 `handler_rolls_back`).

---

## Phase 1: Contract and package

### Before Task 1: gallery separator regression (separate commit)

- [ ] In `src/bin/arcanix-gallery/examples.rs`, fix the reset caption to read `5h · resets in 25 minutes` with one visible space on either side of the middle dot (use the actual localised time and reset strings, not hardcoded English). First add a failing regression test for the real, shared caption/layout, including both English and Russian; prove it passes after the fix. Keep this regression when moving the panel in Task 1. Run both global checks. Commit separately: `fix(gallery): restore spacing around limit separators`.

### Task 1: DS amendment, reference package, failing examples, keyed-row spike

**Files:**
- Modify: `docs/superpowers/specs/2026-12-12-arcanix-design-system-design.md` («Договор для интерфейса плагинов»: templates are additive; `stack` = `column`; plugin variants extend the colour rule; trusted header; link the plugin UI spec).
- Create: `iced-demo/plugins/agent-limits/plugin.toml`, `ui/popup.xml`, `ui/components/account-row.xml`, `ui/components/limit.xml`, `languages/en/main.ftl`, `languages/ru/main.ftl`, `preview/default.json`, `preview/empty.json`, `preview/long.json`, `preview/error.json`, `preview/stale.json`, `icons/*.svg` (four logo tiles).
- Create: `iced-demo/plugins/broken/<case>/` packages, one per case: `vue-shorthand` (`@click`), `if-and-for`, `for-without-key`, `unknown-element`, `unknown-filter-unused-branch`, `component-cycle`, `missing-fluent-id`, `undeclared-local`, `two-effects`, `forbidden-style` (`surface="dialog"`), `shadowed-root` (`for="data in …"`), `newer-minor` (`format = "1.9"`), `dtd`, `secret-in-template` (`expr-text="settings.token"` where `token` is a secret field). Each has `expected.txt` with the one expected code.
- Create: `iced-demo/src/bin/arcanix-gallery/spike_keyed.rs` (`#[cfg(test)] mod spike_keyed;` in `main.rs`; same headless approach as `tests.rs`, no new deps) and a note at the end of the plan file with the result.
- Modify: `src/bin/arcanix-gallery/{examples,main,tests}.rs`, gallery focus plumbing as needed and `src/i18n/{en,ru}.ftl`. Extract the actual gallery comparison panel into `src/bin/arcanix-gallery/limits_panel.rs`, independent of the plugin renderer and usable from Task 10's headless test.

**Interfaces:**
- Consumes: the corrected gallery example, DS, plugin UI spec and existing headless renderer. No parser, registry or plugin library yet.
- **Owner-approved acceptance (2026-12-16):** Task 1 aligns the gallery to the plugin, in this order: four account rows, the selected-account card with two limit bars, then the remaining/used sort switch. Material and dimming stay in a separate gallery block outside the panel. Keep Apply/Reset outside it. Both production paths must expose their own real panel body, including the switch. Compare the entire 380 px-wide panel (same theme panel surface, 16 px insets, full content height) without scene background or demo/trusted header. No selective masking or cropping of controls. Only the normal DS building blocks and test setup may be shared between reference and implementation; never use the plugin renderer to generate its own expected image.
- Produces: the reference package is the acceptance fixture for Tasks 2–10. `plugin.toml`:
  ```toml
  id = "agent-limits"
  publisher = "arcanix"
  version = "0.1.0"
  [ui]
  format = "1.0"
  popup = "ui/popup.xml"
  refresh = "5m"
  [[fields]]          # Shell manifest field shape
  key = "display"
  type = "enum"
  options = ["remaining", "used"]
  default = "remaining"
  [[fields]]
  key = "token"
  type = "secret"
  ```
  Fixture JSON envelope: `{"data": {...}, "settings": {"display": "remaining"}, "clock": "2026-12-13T12:00:00Z", "locale": "ru", "tokens": {}, "actions": [{"id":"load-details","args":["string"]}]}`. Actions are inert mock allow-list entries, not RPC. Optional fixture flag `stale: true` marks retained data; `error: true` with absent data means unavailable; no data and no error means loading. Empty means present data with an empty list. No secret values.
  `data.accounts[]`: `id, name, plan?, logo` (declared asset id, never a path), `reset` (UTC), `remaining` (gallery's 0, 10, 98, 100), `used = 100 - remaining`, `level`. `data.details[id]` contains the name and two limit records for each selectable row, with numeric remaining/used, levels and UTC resets; keep `data.updated` in UTC. Default order is ascending remaining, switching to ascending used reverses it. Both panels initially select Claude. Selection changes the card locally without waiting for effects; guard the details block when no selection or no matching record exists.
  Use the component name as the XML tag, e.g. `<account-row for="a in data.accounts | sort(local.sort)" key="a.id" prop-account="a"/>`. In the component, use `props.account`, `expr-selected="local.selected == props.account.id"`, `on-click="local.selected = props.account.id; action('load-details', props.account.id)"` and `default` for the optional plan. Component calls pass expressions with `prop-`, never markup or arbitrary attributes. Use two `<limit …/>` calls. For `limits-reset = … { $time }`, a `time` element in `until` mode supplies the computed `$time` string on the UI side, not a raw timestamp or a localising filter. Use `<segments bind-value="local.sort" …/>` with stable option values `remaining`, `used` and separate literal FTL ids for their captions. Declare `local` and `local-types` as in the spec.

- [ ] **Step 1:** Write the reference package by hand from `src/bin/arcanix-gallery/examples.rs` (same accounts, times, levels, texts; FTL ids `limits-remaining`, `limits-week`, `limits-reset` with `$time`). Align the gallery as above and cover its real sort control, retained selection and separator regression with headless tests.
- [ ] **Step 2:** Write the broken packages and `expected.txt` files. In the case order above pin `ui-xml`, `ui-if-and-for`, `ui-for-without-key`, `ui-unknown-element`, `ui-expr-filter`, `ui-component-cycle`, `ui-missing-fluent-id`, `ui-undeclared-local`, `ui-handler-two-effects`, `ui-forbidden-style`, `ui-shadowed-root`, `ui-format-unsupported`, `ui-xml-dtd`, `ui-secret`. Each example is otherwise valid, with the necessary manifest, English strings and entry point. Test these at the first applicable pipeline stage, not only after Task 7.
- [ ] **Step 3: Keyed-row spike.** In a `#[cfg(test)]` module use two rows with stable numeric keys (`Copy + PartialEq`) and a `text_input` each, focus B, swap the rows keeping the widget tree, drive a real headless update and type a character. Record which row actually receives input, focus and model values, not just rebuilt labels, in `## Spike result`. Check model selection by key independently. The input is spike-only: no editable widgets in production repeats. If the result breaks Task 8's model of keyed selection, **stop and ask the owner**, don't silently substitute positional state.
- [ ] **Step 4:** Amend the DS spec section.
- [ ] **Step 5: Commit** `docs(plugin-ui): reference package, failing examples, DS amendment`.

## Phase 2: Loader, compiler, check, preview

### Task 2: Diagnostics, limits, manifest, package reader

**Files:**
- Create: `src/plugin_ui/mod.rs` (`pub mod plugin_ui` in `src/lib.rs`), `src/plugin_ui/limits.rs`, `src/plugin_ui/manifest.rs`, `src/plugin_ui/package.rs`, `src/plugin_ui/images.rs`, `src/plugin_ui/tests/mod.rs`.
- Modify: `src/theme/diag.rs` (new `DiagKind` variants), `src/i18n/en.ftl`, `src/i18n/ru.ftl`, `Cargo.toml` (`toml`).

**Interfaces:**
- Consumes: Task 1 package and fixture format, existing `theme::{Budget, plain, read_bounded, safe_svg}`, image and serde_json. Own the input data/fixture limits here so even the checker and compiler cannot first cache unchecked values. Do not depend on the expression engine, renderer or widgets.
- Produces:
  ```rust
  pub struct Report { pub diag: Diagnostic, pub severity: Severity, pub file: String,
                      pub range: Option<std::ops::Range<usize>>, pub component_path: Vec<String>,
                      pub suggestion: Option<String>, pub location: Location }
  pub struct Location { pub line: usize, pub col: usize, pub end_line: usize, pub end_col: usize }
  pub enum Severity { Error, Warning, Observation }
  pub struct Manifest { pub id: String, pub publisher: String, pub version: String,
                        pub ui: UiSection, pub fields: Vec<FieldDecl> }
  pub struct UiSection { pub format: (u16, u16), pub popup: Option<String>,
                         pub windows: BTreeMap<String, String>, pub settings: Option<String>,
                         pub refresh: Option<Duration> }
  pub struct FieldDecl { pub key: String, pub kind: FieldKind /* Bool|Int|Float|Enum(Vec<String>)|Text|Secret */, pub default: Option<serde_json::Value> }
  pub struct PackageFiles { pub root: PathBuf, pub manifest: Manifest, pub reports: Vec<Report>,
                            pub files: BTreeMap<String, Vec<u8>>, /* relative paths; no rejected or secret payloads */
                            pub images: ImageTable, pub fixtures: BTreeMap<String, Fixture> }
  pub struct ImageTable { /* safe literal paths & declared ids → bounded shared bytes, metadata, on-demand cache */ }
  pub struct Settings { /* validated public field values + separate secret presence flags only; no raw secret */ }
  pub enum Snapshot { Loading, Ready(Value), Stale(Value), Error }
  pub struct Fixture { pub snapshot: Snapshot, pub settings: Settings, pub clock: SystemTime,
                       pub locale: Option<String>, pub tokens: Value, pub actions: ActionTable }
  pub struct ActionTable { /* mock id → argument schema; no invokers */ }
  pub fn check_data(v: &Value) -> Result<(), Report>;
  pub fn read_package(root: &Path) -> Result<PackageFiles, Vec<Report>>;
  pub const SUPPORTED: (u16, u16) = (1, 0);
  ```
  `variants` in `[ui]` parses but yields a `Warning` «not available in this preview» (reserved); return all warnings on success too. Compute 1-based positions (exclusive end, Unicode character columns) from byte spans while sources are available; whole-file issues start at 1:1. Keep file/position metadata independent of filesystem reads, including for errors after loading.

  Validate field types, enum options, defaults, fixture values, and the full UTC instant without a new date crate. **Reject** defaults or fixture `settings` values for a secret field, even when null; no raw secret in a successful package, serialised context, cache, diagnostic or log. Presence comes only from a separately supplied boolean flag, false if not supplied. Never give raw settings to later stages. Bound JSON before use (including keys, depth, aggregate bytes; no unbounded deserialisation). A declared mock error is a valid fixture state, not a malformed fixture.

  Own resource validation here: register only safe literal package assets and unique declared ids (e.g. the four `icons/<id>.svg` stems); reject unresolved, unsafe or ambiguous lookups. Inspect raster dimensions with checked multiplication before decode, enforce `theme::IMAGE_SIDE`, `theme::safe_svg`, `theme::SVG_LIMIT` and bounded SVG output dimensions. Reserve the combined 8 Mpx across assets **before** materialisation. Decode lazily from the same bounded bytes, share once across windows, release on package unload; never reopen using a name supplied by data. Keep UI-only handles out of worker payloads.

- [ ] **Step 1: Failing tests** in `src/plugin_ui/tests/mod.rs`: `reads_reference_package` (manifest id/publisher, popup path, `refresh == 300 s`, two fields, `token` is `Secret`); `refresh_minimum` (`"10s"` → error code `ui-refresh-too-short`); `newer_minor_rejected` (broken `newer-minor` → `ui-format-unsupported`); `escape_rejected` (`popup = "../x.xml"` → `DiagKind::FileEscape`); `package_budget_shared` (temp package with UI files totalling > 2 MiB → `ui-limit`); `component_name_one_segment` (`components/a/b.xml` → error).
- [ ] Test secret defaults and fixture values (marker never appears in reports), valid secret presence, malformed settings/fixtures, warnings on success, symlink/reparse point directories, oversized or excessive files/tags, mixed-file package exhaustion, invalid SVG, oversize raster headers and cumulative pixel overflow. Check lazy asset reuse after the source on disk changes.
- [ ] **Step 2:** Run `cargo test --release --lib plugin_ui` — fail.
- [ ] **Step 3:** Implement. Read `plugin.toml`, walk only `ui/`, `ui/components/`, `preview/`, `languages/<tag>/`, `icons/` and literal package assets within approved roots; bounded, non-recursive below these. Check `plain` on root and components **before** each `read_dir`, fail closed on unsafe links and bound all entries including ignored names before collecting/sorting. Every read uses `read_bounded` with one shared byte budget.
- [ ] **Step 4:** Run `--lib plugin_ui`, then the full suite (FTL coverage tests) — pass.
- [ ] **Step 5: Commit** `feat(plugin-ui): manifest, package reader, diagnostics`.

### Task 3: Bounded XML and element registry

**Files:**
- Create: `src/plugin_ui/xml.rs`, `src/plugin_ui/registry.rs`.

**Interfaces:**
- Consumes: Task 1 markup contract and Task 2 limits, diagnostics and manifest/fixture shapes. XML parsing is independent of expression compilation.
- Produces:
  ```rust
  pub struct XNode { pub name: String, pub attrs: Vec<XAttr>, pub children: Vec<XNode>, pub range: Range<usize> }
  pub struct XAttr { pub name: String, pub value: String, pub range: Range<usize> /* value range in source */ }
  pub fn parse_xml(file: &str, src: &str) -> Result<XNode, Vec<Report>>;

  pub struct ElementSpec { pub name: &'static str, pub attrs: &'static [AttrSpec],
                           pub children: Children /* None|Any|Only(&[&str]) */,
                           pub events: &'static [&'static str], pub since: (u16, u16), pub reserved: bool }
  pub struct AttrSpec { pub name: &'static str, pub ty: AttrType, pub required: bool,
                        pub default: Option<&'static str>, pub expr: bool /* may be given as expr- */ }
  pub enum AttrType { Text, Bool, Number, Enum(&'static [&'static str]), Icon, Image, FluentId, Json, Path }
  pub static REGISTRY: &[ElementSpec];
  pub fn element(name: &str) -> Option<&'static ElementSpec>;
  pub fn xsd() -> String;
  pub fn llms_txt() -> String;
  pub fn reference_md() -> String;
  pub fn manifest_schema() -> serde_json::Value;
  pub fn fixture_schema() -> serde_json::Value;
  ```
  Registry v1: `column row card list scroll spacer divider text icon image value meter progress time badge skeleton detail button toggle checkbox segments select slider input`; preserve DS `stack` = `column` and `action` as the action-button spelling with the same typed click contract, not an automatic effect. Reserved: `grid tabs secret header slot`. Comments and whitespace text are dropped; any other text content is an error (text goes through attributes). Enforce limits during parsing/traversal, including namespaced tags/attributes and entity syntax in source, not just decoded values. Preserve ranges in the original UTF-8 input; XML-escaped values may report the whole attribute.

  Registry, XSD and compiler must agree on:
  - `window`: only `format, kind, local, local-types`; `component`: only `format, name, props`. Root, component call and ordinary element are different contexts. Calls take the declared `prop-*` expressions and structural directives only, not children. Reject conflicting directives, empty keys, invalid `else` values and branch gaps.
  - Layout containers own child policies, gap/padding `s|m|l`, align/fill from fixed token sets. Encode cardinality (including single scroll body), no children for leaves; do not allow arbitrary theme keys. Structural directives are not style attributes.
  - Text properties use exactly one of literal, literal Fluent id with optional JSON argument expressions, or expression; arguments require an id. Apply the same rule to named text slots. Content types include title/body/caption/strong roles, secondary tone, safe asset ids or literal paths, finite numbers and typed time values. Meter/progress/detail use 0…100 and `ok|warn|critical|neutral|accent`. Register the Task 1 `detail` slots (tile, title, optional secondary, reset, amount, level, selected, click), typed time formatting (including the implicit `$time` on reset labels), and literal segment labels separate from bound values.
  - `button` variant `glow|primary|secondary|quiet`; click only for activatable elements. Only declared input events/bindings; bool for toggle/checkbox, nonempty distinct choices and valid value for segments/select, finite range with positive step for slider, text/number for input. Validate literal constraints at compile and dynamic ones at render/input time. No dynamic theme/map indexing. Record required/default, expression eligibility, allowed child types/counts and events **per element** rather than accepting arbitrary common attributes.

- [ ] **Step 1: Failing tests:** `xml_rejects` table over broken `vue-shorthand`, `dtd`, a namespaced attribute, `&custom;`, depth 33, 65 attributes, 4 097-byte attribute → expected codes; `xml_ranges` (range of `expr-title` value in `popup.xml` slices back to the source text); `registry_unique_and_reserved` (no duplicate names; no attribute starts with a reserved prefix; `grid` is `reserved`); `xsd_and_llms_up_to_date` (`xsd()` equals `plugins/schema/arcanix-ui-1.xsd`, `llms_txt()` equals `plugins/schema/llms.txt`; the llms text contains the Vue → Arcanix table from the spec).
- [ ] **Step 2:** Run `--lib plugin_ui` — fail.
- [ ] **Step 3:** Implement; generate and commit `plugins/schema/{arcanix-ui-1.xsd,llms.txt,reference.md,manifest.schema.json,fixture.schema.json}` (written by `arcanix-check --emit-schema <dir>` in Task 7; until then a test-only writer behind `UPDATE_SCHEMA=1`). Check all five for drift now, plus aliases, typed attribute/event/child constraints, reserved roots and all Task 1 source files. JSON Schema describes the parsed manifest and fixture envelope including the data slot, not the deferred RPC protocol.
- [ ] **Step 4:** Run — pass.
- [ ] **Step 5: Commit** `feat(plugin-ui): bounded XML and element registry`.

### Task 4: Expressions and handler grammar

**Files:**
- Create: `src/plugin_ui/expr.rs`, `src/plugin_ui/handler.rs`; `Cargo.toml` (`minijinja`).

**Interfaces:**
- Consumes: Task 1 examples, Task 2 limits, diagnostics and sanitised `Settings`; accepts the lexical roots of the site being compiled. No dependency on `Package`, `Template` or `View`.
- Produces:
  ```rust
  pub struct Exprs { /* package-local owned expressions by id borrowing the shared static environment */ }
  pub struct ExprId(u32);
  pub struct EvalContext<'a> { /* borrowed/shared bounded JSON roots, &Settings, visible props and loop bindings */ }
  impl Exprs {
      pub fn new() -> Self;
      pub fn compile(&mut self, src: &str, roots: &[&str]) -> Result<ExprId, ExprError>; // checks roots & filters statically
      pub fn eval(&self, id: ExprId, ctx: &EvalContext<'_>, budget: &mut RenderBudget) -> Result<serde_json::Value, ExprError>;
  }
  pub struct ExprError { pub code: &'static str, pub offset: Option<usize>, pub suggestion: Option<String> }
  pub struct RenderBudget { /* one checked counter + expansion, retained bytes and output bounds */ }

  pub struct Handler { pub assigns: Vec<(String /*local key*/, ExprId)>, pub effect: Option<EffectSpec> }
  pub enum EffectSpec { Action { id: String, args: Vec<ExprId> }, Open { window: String } }
  pub fn parse_handler(src: &str, exprs: &mut Exprs, roots: &[&str]) -> Result<Handler, ExprError>;
  ```
  Initialise one read-only long-lived `Environment::empty()` separately (e.g. `LazyLock`); use `compile_expression_owned` for package-owned inputs, no self-referential struct or leaked package strings. Enforce strict undefined at evaluation **and** at result conversion; `default` handles absent optional values explicitly. Use `minijinja::machinery::parse_expr` on every expression, including handler RHS/args, unreachable branches and nested filter arguments. Walk the full AST for depth, roots, field paths and approved filters/calls; `undeclared_variables` alone is not sufficient. Retain checked references and spans for Task 5's site-specific resolution, including declared settings and component props.

  No methods or arbitrary calls. Only `settings.has('literal-field')` can query presence; validate the declared key, resolve on a restricted settings object, and keep flags outside the public JSON map. Reject direct secret dot/bracket reads, dynamic indexing of settings and attempts to export the settings object as a whole; never insert a secret value into any VM root. Filters: `percent(x, max=100)`, `level(x, thresholds=[warn, critical])` → `"ok"|"warn"|"critical"`, `sort(list, key)` (scalar key, list ≤ 1 000, charges `n log n` units), `round(x, digits=0)`, `default(x, v)`, `length(x)`. Sort ascending, stable for ties. Validate types and finite results, including divide-by-zero and range errors. Split handler statements/arguments only outside quotes, escapes and nested delimiters.

  **Fuel:** a fresh VM fuel cap on each `eval` is not a shared budget. Precharge a conservative upper bound for the compiled loop-free expression (e.g. instruction count from `machinery::CodeGenerator` for the validated AST, with no backward jumps), in addition to the VM cap. Charge real extra work such as `n × ceil(log2(n))` before sorting, using the same render-local counter accessible to filters, not a mutable global on the environment. Bound values, copies and intermediates **before** expensive operations (including sequence repetition, concatenation and large container materialisation). Reject operations whose expansion cannot be bounded. No per-expression reset, cross-thread sharing of counters or cloning the full snapshot per node.

- [ ] **Step 1: Failing tests:** `expr_unknown_filter` (`a | upper` → `ui-expr-filter`, suggestion none); `expr_unknown_root` (`dta.x` → `ui-expr-root`, suggestion `data`); `expr_strict_undefined` (`data.missing` on `{}` → error, not empty string); `expr_fuel` (`range`-free deep nested `sort` over 1 000 items with budget 1 000 → `ui-budget`); `filters_values` (`77 | level([50, 20])` → `"ok"`, `10 | level([50,20])` → `"critical"` — thresholds mean remaining percent; `0.774 | percent(1) | round` → `77`); `handler_grammar` table: `"local.a = 1; local.b = local.a + 1; action('x', a.id)"` ok; `"action('x'); open('y')"` → `ui-handler-two-effects`; `"open('y'); local.a = 1"` → `ui-handler-effect-not-last`; `"local.a = 'a;b'"` keeps the quoted semicolon; `"data.x = 1"` → `ui-handler-assign-target`.
- [ ] Cover depth 33, disallowed methods/indirect calls, unknown filters inside unused branches, bracket/dynamic secret access, aggregate exhaustion across many cheap evaluations, oversized intermediate results, and two independent renders with isolated budgets.
- [ ] **Step 2:** Run `--lib plugin_ui::tests::expr` and `::handler` — fail.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run — pass.
- [ ] **Step 5: Commit** `feat(plugin-ui): expressions, filters, handler grammar`.

### Task 5: Compiler to template IR

**Files:**
- Create: `src/plugin_ui/compile.rs`, `src/plugin_ui/strings.rs`.
- Modify: `src/i18n/{mod,packs}.rs` (`pub fn chain(&self) -> Vec<Tag>` on `Localiser`; expose a crate-internal untrusted filter **parameterised by schema**, keeping the app and theme paths unchanged).

**Interfaces:**
- Consumes: Task 1 examples, Task 2 files/reports/fixtures/images, Task 3 XML/registry, Task 4 expression arena, handler parser and reference metadata.
- Produces:
  ```rust
  pub struct Package { pub manifest: Manifest, pub windows: BTreeMap<String /*"popup"|name|"settings"*/, Template>,
                       pub components: BTreeMap<String, Template>, pub strings: PluginStrings,
                       pub exprs: Exprs, pub fixtures: BTreeMap<String, Fixture>, pub images: ImageTable }
  pub fn compile(files: PackageFiles) -> (Option<Package>, Vec<Report>);
  pub struct Template { pub kind: WindowKind /* Popup|Window|Settings|Component */, pub root: TNode,
                        pub local: Vec<LocalDecl>, pub props: Vec<(String, PropType)> }
  pub struct LocalDecl { pub key: String, pub ty: LocalType /* String|Number|Bool|Enum(Vec<String>) */, pub init: serde_json::Value }
  pub struct SourceSite { /* file, original byte span, Location, component call path */ }
  pub struct Binding { pub key: String, pub site: SourceSite } // validated local binding
  pub struct TNode { pub site: SourceSite, pub node: NodeKind /* retain sites for individual attrs, handlers and directives too */ }
  pub enum NodeKind {
      El { spec: &'static ElementSpec, props: Vec<(&'static str, Prop)>, events: Vec<(&'static str, Handler)>, binding: Option<Binding>, children: Vec<TNode> },
      If { branches: Vec<(Option<ExprId>, TNode)> },
      For { var: String, list: ExprId, key: ExprId, body: Box<TNode> },
      Call { component: String, props: Vec<(String, ExprId)> },
  }
  pub enum Prop { Lit(serde_json::Value), Expr(ExprId), Text(TextSrc) }
  pub enum TextSrc { Lit(String), Id { id: String, args: Vec<(String, ExprId)> }, Expr(ExprId) }
  pub struct PluginStrings { /* per tag: FluentResource filtered as untrusted; arg schema from en */ }
  impl PluginStrings { pub fn t(&self, l: &Localiser, id: &str, args: &[(&str, Arg)]) -> String; pub fn has(&self, id: &str) -> bool; }
  ```
  Compile every declared window, every component (including unreferenced ones) and every branch. Pass through Task 2 warnings. Check root kind against manifest, names against files, uniqueness, reserved names, Task 3 element/attribute/event/child/slot constraints, literal/expression/binding conflicts, lexical scope and no shadowing. Resolve component tags against declarations; check expanded depth by graph traversal without eagerly expanding the graph. Check static data paths against any supplied data schema, including references in handlers and inactive branches; without a schema defer genuinely data-dependent checks to fixture evaluation. Store stable structural paths and independent expression/handler sites for diagnostics and later dispatch. Preserve a keyed selection's association with the appropriate loop and local declaration, including through a component; do not infer selection by scanning all string locals.

  Checks (each its own code): unknown element/attribute; reserved element; literal+`expr-` on one property; `if`+`for`; `for` without `key`; `else`/`else-if` not after `if`; component unknown/cycle (DFS over `Call`); prop missing/unknown/type; `local` key undeclared or initial value not matching `local-types`; handler assigns to undeclared key; `action` id not of form `[a-z0-9-]{1,64}`; `open` target not a manifest window; `text-id` missing in `en` FTL or args not matching en schema; any access forbidden by Task 4's secret rules; `bind-value="settings.*"` in any window (reserved in this plan → `ui-reserved`); invalid local bindings; repeated editable inputs or bindings (including in called components); `action`/`open` reachable transitively from settings; icon or image not in the approved Task 2 table; forbidden style names.

  Build the plugin's own English parameter schema **fallibly**, across files in deterministic order. Do not call the trusted static `schema()` on plugin data or use the app's `SCHEMA` as the allow-list. Apply the untrusted pack limits/subset and cycle/expansion checks per language, including English. Reject missing English ids, duplicates, bad arguments and invalid references; account for Task 1's typed time label. Keep UI-side bundles separate from the sendable render input. `PluginStrings::t` looks up the plugin scope only (never app messages), per tag of `l.chain()`, and falls back to the id.

- [ ] **Step 1: Failing tests:** `compiles_reference` (no errors; popup has one `For` over `data.accounts` with key `a.id`; two components); `broken_examples` iterates `plugins/broken/*` and asserts exactly the code in `expected.txt` is reported at least once and no `Error` is reported for `agent-limits`; `plugin_strings_isolated` (plugin `en.ftl` defining `nav-menu` does not change `Localiser::t("nav-menu")`, and `PluginStrings::t(l, "nav-menu")` returns the plugin text; ru falls back to en per id).
- [ ] Add cases for malformed untrusted English (no panic), cross-file `$time` schema, invalid unused components, deep acyclic chains, shadowed roots, missing/duplicate/ill-typed slots, forbidden attributes on roots, public/secret settings reads and settings effects or repeated edits hidden behind component calls.
- [ ] **Step 2:** Run — fail.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `--lib plugin_ui` and full suite — pass.
- [ ] **Step 5: Commit** `feat(plugin-ui): template compiler and plugin strings`.

### Task 6: Render to `View` under a whole-render budget

**Files:**
- Create: `src/plugin_ui/render.rs`.

**Interfaces:**
- Consumes: Tasks 1–5, including validated Task 2 snapshots/settings, Task 3 dynamic constraints, Task 4 `Exprs::eval` and `RenderBudget`, Task 5 `Package`/`Template` and sources. No Task 8 window state needed: extract validated local defaults from the compiled template here for reuse by Tasks 7 and 8.
- Produces:
  ```rust
  pub struct Scope<'a> { pub snapshot: &'a Snapshot, pub local: &'a Value, pub settings: &'a Settings, pub theme: &'a Value }
  pub fn render(pkg: &Package, window: &str, scope: &Scope) -> View;   // Send, no iced types
  pub enum View { Ready(VNode), Stale(VNode), Loading(VNode /* skeleton root */), Error(Report) }
  pub struct FocusKey { pub path: Vec<u32>, pub keys: Vec<String> } // static call-site path + enclosing loop keys
  pub struct VNode { pub el: &'static str, pub props: BTreeMap<&'static str, Value>, pub text: Option<VText>,
                     pub events: Vec<(&'static str, HandlerRef)>, pub binding: Option<Binding>,
                     pub id: FocusKey, pub key: Option<String>, pub children: Vec<VNode> }
  pub enum VText { Lit(String), Id { id: String, args: Vec<(String, Value)> } }
  pub struct HandlerRef { pub element: FocusKey, pub template: String, pub event: &'static str,
                          pub handler_id: u32, pub captures: Captures /* bounded shared loop bindings and evaluated component props */ }
  ```
  Use one render budget for the entire tree. Charge before every loop iteration, component call, expression (including VM fuel), sort, capture, copy and text append. Check limits before allocation, including expanded depth, nodes, retained captures/props and repeated subtrees. Carry the remaining text allowance to the UI-side formatting pass (Task 9); count the final localised strings, not just ids. Exhaustion produces a bounded error state, no partial UI. Do not retain duplicate snapshots in handlers. Require a `Send` worker payload and output (no `Localiser` or widget objects); split sendable render input from UI resources if needed.

  Loading produces skeletons with no expression evaluation. Empty is ready, stale keeps content with a visible mark, error-without-data uses the fixed error state. Use Task 2's `check_data` once per snapshot, outside per-node work. Resolve component props in the caller, expose only the component scope, validate dynamic values against the registry before constructing a widget, and propagate row keys through calls. Reject empty, duplicate or non-string sibling keys (`ui-key`). Keep identifiers stable on reorder: never use the current array index as the logical key. Retain source sites for failures and enough typed label arguments to defer localisation to Task 9.

- [ ] **Step 1: Failing tests:** `renders_reference_default` (fixture `default`: 4 `detail` nodes keyed `codex, claude, antigravity, copilot`; Claude row `selected == true` for initial `local.selected = "claude"`); `missing_path_is_error_state` (remove `plan` from one account in a template that uses `a.plan` without `default` → `View::Error` with code `ui-expr-undefined`); `no_snapshot_loading` (`Snapshot::Loading` → `View::Loading`, no expression evaluated — assert via a counting `Exprs` hook); `budget_stops_quadratic_loop` (synthetic template, nested `for` 1 000×1 000 → `View::Error(ui-budget)` in < 1 s); `duplicate_key` → `ui-key`; `data_limits` (depth 17 → rejected); `render_is_send` (`fn assert_send<T: Send>()` on `View`).
- [ ] Cover empty/stale/error fixtures, null or empty keys, invalid dynamic ranges/asset ids, repeated sorts under one budget, deep expansions and bounded captures. Assert that no secret marker reaches the view or reports.
- [ ] **Step 2:** Run — fail.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run — pass.
- [ ] **Step 5: Commit** `feat(plugin-ui): budgeted render to view model`.

### Task 7: `arcanix-check`

**Files:**
- Create: `src/bin/arcanix-check.rs`, `src/plugin_ui/check.rs`.

**Interfaces:**
- Consumes: Task 1 fixtures, Task 2 `read_package` and reports, Task 3 generators, Tasks 4–6 `compile` and `render` with initial locals. No `WindowState` or live GUI.
- Produces: `pub fn check(root: &Path) -> Vec<Report>` — compile, then render every window against every fixture (only fixture-dependent observations, e.g. a data path missing with no declared schema, become `Observation`s). CLI: `arcanix-check <dir> [--json] [--lang en|ru]`, `arcanix-check --emit-schema <out-dir>`. Text line format: `<severity> <code> <file>:<line>:<col> [<component path>] <message>[ (did you mean <x>?)]`. JSON: array of `{code, severity, file, line, col, end_line, end_col, path, message, suggestion}`. Exit code 1 if any `Error`, else 0. Messages via `Localiser` (`--lang`, default from OS).
  Preserve warnings, severity and Task 2/5 source locations without reopening files. A declared error-state fixture is valid. Invalid declarations, key/structure/budget violations and declared data-schema mismatches stay errors. Do not let fixtures suppress other branches or unused components. Keep diagnostics bounded and deterministic; don't print secret values or raw parser snippets. `--emit-schema` emits all five Task 3 artefacts.

- [ ] **Step 1: Failing tests** (integration test `tests/arcanix_check.rs` running the built binary via `env!("CARGO_BIN_EXE_arcanix-check")`): `check_reference_clean` (exit 0, empty stdout); `check_broken_json` (for each broken package, `--json` output parses and contains the expected code with a line ≥ 1; exit 1); `check_did_you_mean` (`dta.x` → suggestion `data`); `emit_schema_matches_committed`.
- [ ] Cover warning survival, original Unicode locations/context for nested component failures, observations vs fatal errors, secret-free diagnostics in both output formats and EN/RU messages.
- [ ] **Step 2:** Run `cargo test --release --test arcanix_check` — fail.
- [ ] **Step 3:** Implement; line/col from byte ranges.
- [ ] **Step 4:** Run — pass.
- [ ] **Step 5: Commit** `feat(plugin-ui): arcanix-check CLI`.

### Task 8: Local state, gestures and effects

**Files:**
- Create: `src/plugin_ui/state.rs`.

**Interfaces:**
- Consumes: Task 1 keyed-row spike, Task 2 `Settings`/`ActionTable`, Task 4 `Handler`/`EvalContext`, Task 5 `Template.local` and bindings, Task 6 `View`/`FocusKey`/`HandlerRef` with stable keys and captures. This is the model, not an iced widget.
- Produces:
  ```rust
  pub struct WindowState { pub local: Value, pub focus: Option<FocusKey>, pub revision: u64,
                           /* private current & previous row order, selected bindings, active handlers,
                              armed press, consumed gesture tracking and bounded iced key map */ }
  pub struct Epoch { /* package identity/version or hash, generation, window instance, data revision */ }
  pub struct Gesture { /* private element, event, handler identity, epoch, one-shot nonce; no Clone/Copy */ }
  pub struct RunContext<'a> { /* current Epoch, snapshot, Settings, semantic theme values and ActionTable */ }
  pub enum Effect { Action { id: String, args: Vec<Value>, row: Option<String>, revision: u64 }, Open { window: String } }
  impl WindowState {
      pub fn new(t: &Template) -> Self;
      pub fn run(&mut self, pkg: &Package, h: &HandlerRef, gesture: Option<Gesture>, cx: &RunContext<'_>) -> Result<Option<Effect>, Report>;
      pub fn input(&mut self, id: &FocusKey, value: Value, epoch: &Epoch) -> Result<(), Report>;
      pub fn on_data(&mut self, pkg: &Package, window: &str, view: &View, epoch: Epoch); // re-anchors selection/focus by key
  }
  ```
  Reconcile against the accepted view: store the previous and current ordered keys per list, validated binding and handler identities. Reorder preserves focus and selected key. Removing the selected row picks the next surviving row from the prior order, else `null` (an internal no-selection state, not a new permitted assignment type). Re-render after re-anchoring; never relocate an unrelated local variable. Clear stale focus or re-anchor it by valid key. For iced's `Copy + PartialEq` key, use a bounded, collision-free stable numeric mapping; never equate positions or unchecked hashes. Model identity survives widget-tree reorder independently of the spike.

  Arm only on a real press; issue a private one-shot gesture on the matching completed release or equivalent keyboard activation. Cancel on pointer cancellation, focus loss, removal or epoch change. No auto-repeat, load, timer or input-granted effects. Recheck element, handler/event, window, package, generation, revision, enabled state and live key chain against the current view before consuming the grant. Reject stale or mismatched dispatch; do not run old captures. Validate the current action allow-list and argument types, or the declared open target. Never execute an effect in this plan.

  Build the evaluation context from current roots and verified captures. Evaluate assignments in order on a bounded copy, validate types and effect arguments, then commit atomically; any failure rolls back. A current handler without a gesture may still update locals but returns no effect. `input` resolves the current `bind-value` target, validates type/range/choice and updates only that local; it cannot grant an effect.

- [ ] **Step 1: Failing tests:** `handler_rolls_back` (`local.sort = 'bogus'` → error, `local` unchanged, no effect); `effect_needs_gesture` (`run(.., None, ..)` with `action(...)` → assignments applied, effect `None`); `selection_follows_key` (select `claude`, new data without `claude` → selection `antigravity`; reorder rows → selection stays `claude`); `stale_row_no_effect` (row removed between press and run → `None`).
- [ ] Test wrong-element, wrong-handler and old-epoch releases, cross-window dispatch, replay, disabled controls, cancelled presses, missing action or wrong argument type, invalid open, rollback on effect argument error, selection removal at end, nested repeated keys and stable focus on reorder. Verify the input path and absence of secrets in locals/effects.
- [ ] **Step 2:** Run — fail.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run — pass.
- [ ] **Step 5: Commit** `feat(plugin-ui): local state, gestures, effects`.

### Task 9: iced renderer for `View`

**Files:**
- Create: `src/plugin_ui/view.rs`.
- Modify: `src/theme/widget.rs` only to expose or adapt an existing building block for real input phases if necessary; preserve existing gallery behaviour, no new raw styles (`tests/no_raw_styles.rs`).

**Interfaces:**
- Consumes: Task 1 gallery reference, Task 2 `ImageTable`, Task 3 registry, Task 5 `PluginStrings`, Task 6 `View` and text budget, Task 8 `WindowState` and gesture/epoch contract, `Localiser`, `ArcanixTheme`.
- Produces:
  ```rust
  #[derive(Clone, Debug)]
  pub enum UiMsg { Press(FocusKey), Release(FocusKey), Cancel, Input(FocusKey, Value) } // tag with source epoch in map
  pub struct Ctx<'a> { pub theme: &'a ArcanixTheme, pub l: &'a Localiser, pub strings: &'a PluginStrings,
                       pub images: &'a ImageTable, pub state: &'a WindowState, pub now: SystemTime }
  pub fn element<'a, M: Clone + 'a>(view: &'a View, cx: Ctx<'a>, map: impl Fn(UiMsg) -> M + Clone + 'a) -> iced::Element<'a, M, ArcanixTheme>;
  ```
  Mapping uses existing building blocks only: `t.text(role, …)`, `t.icon`, `press` (variants `glow→Glow, primary→Primary, secondary→Secondary, quiet→Ghost`), `segments`, `slider`, `toggle`, `checkbox`, `progress_bar` with `level` class, `backdrop(t, "card", …)` for `card`, `keyed_column` for `for` output. `detail` reproduces the gallery row from Task 1’s `limits_panel.rs` (tile 24, title + secondary, `TIME_WIDTH` wrapping time column, bar 56, percent 40, chevron, `Row(selected)` class). `time` formats with `l.until/ago/duration` from `now`; `value format="percent"` uses `l.number("format-percent", …)`. `Loading` renders `skeleton`s; `Error` renders a fixed shell error card (`ui-error-state` text, no plugin text). Gap tokens: `s=6, m=8, l=14` read from theme `space.*` where present. Use typed validated values and fixed token lookups only (`theme.n/c` index their maps directly). Reuse safe decoded handles at bounded sizes. Resolve plugin ids, typed time labels and pseudo-localised arguments in a bounded pass before widget construction; if final text exhausts Task 6's shared allowance, render the fixed error state. Mark stale content distinctly.

  Task 1 geometry: the independent gallery panel is `limits_panel::panel(theme, localiser, &state)`. Reproduce the six columns in the plugin renderer, **not** by calling the gallery or sharing its layout. The DS `detail_press` uses normal press behaviour with the `Row(selected)` class, 7 px vertical / 6 px horizontal padding and content-driven height. A 380 px panel with 16 px insets gives 348 px rows, 336 px content. Five 4 px gaps, a 24 px tile, 56 px bar, 40 px right-aligned percent (`strong` at `font.caption.size` to fit 100% in fallback fonts) and 14 px chevron leave 182 px. Split these between (title + optional « · » + secondary) and right-aligned time with `FillPortion(11)` and `FillPortion(10)`; the latter constrains the word-wrapping `TIME_WIDTH` text. The switch is full width; use 6 px between rows and between list, card and switch.

  Wire actual pointer and keyboard phases into Task 8. The existing `press` publishes a completed message, not two phases; do not fabricate matching Press/Release from an ordinary callback. Suppress repeat, handle cancellation/focus loss, and translate bound inputs using the current typed option value, not its index or translated label. Use model keys for row focus and visual selection; no editable input inside a repeat.

- [ ] **Step 1: Failing tests** (headless, `test_renderer` pattern from `src/bin/arcanix-gallery/tests.rs`): `view_builds_every_element` (a synthetic package using each non-reserved element builds without panic in both themes); `press_release_same_element` (simulated press on row A, release on row B → no `Release` for A is turned into a gesture); `no_snapshot_shows_skeletons`.
- [ ] Include a positive real gesture, keyboard repeat/cancel, same-length reorder, typed input propagation, stale marker, final FTL overflow and safe failure on invalid asset, range, empty options or theme token. Use both themes with headless events.
- [ ] **Step 2:** Run — fail.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run — pass.
- [ ] **Step 5: Commit** `feat(plugin-ui): iced renderer for templates`.

### Task 10: `arcanix-preview` and reference acceptance

**Files:**
- Create: `src/bin/arcanix-preview/main.rs`, `src/bin/arcanix-preview/tests.rs`.
- Modify: `src/i18n/mod.rs` — expose en-XA outside `cfg(test)` as `Localiser::pseudo(packs)` (developer feature, spec «Preview»); add preview UI strings to `en.ftl`/`ru.ftl`.

**Interfaces:**
- Consumes: Task 1 real gallery panel and fixtures; Task 2 validated packages, snapshots, action schemas and images; Task 3 registry; Tasks 4–6 compiler/worker render contract; Task 7 checker; Task 8 accepted view, gestures and state; Task 9 widget/event mapping.
- Produces: `arcanix-preview <dir> [--window popup] [--fixture default]`. Borderless resizable window (same grips as the gallery), left: rendered window inside a preview-only frame that imitates the trusted header (icon, plugin name, publisher, «плагин» marker); right: controls — window, fixture (`default/empty/long/error/stale`), theme (`arcanix`/`arcanix-light`), language (`ru/en/en-XA`), «Эффекты» log listing produced `Effect`s (never executed), diagnostics list from `check`. Fixed clock from the fixture. Rendering runs through `Task::perform` with at most **one active and one latest pending** render; coalesce updates, drop stale generations, and never move UI-only bundles/widgets into the worker. Use Task 8 epoch checks for input. Never writes the profile. Bound and bidi-isolate untrusted frame values, clip template content to its own area. Apply pseudo-localisation to plugin strings as well as shell labels.

- [ ] **Step 1: Failing tests:** `reference_matches_gallery` (render the **two independent live implementations** from Task 1 and Task 9 with tiny-skia, fixture `default`, ru, both built-in themes, identical clock/font/scale/background, 380 px wide and matching full panel height. Include all four rows, selected card with both bars, and the sort switch with all spacing/insets. Exclude only the scene, separate settings block including Apply/Reset and the two different headers. Require per-channel difference ≤ 8 on ≥ 99 % of pixels in each theme; no rescaling, masks, unmatched controls or threshold relaxation); `selection_and_sort` (simulate click on Codex row → selected and details change; switch `segments` to «used» → order changes, selection stays Codex); `language_switch_keeps_state` (ru → en keeps `local` and focus); `pseudo_fits_reference` (en-XA: every `detail` row height equals the ru row height ± 1 line; no text node exceeds its bounds — reuse the gallery overflow helper); `effects_logged_not_run` (click producing `action('load-details', …)` appends to the log; no process spawned, no file written — assert the temp profile dir stays empty); `stale_render_dropped` (inject completion messages for generations 2 then 1 → model shows 2; separate test checks the actual queue never has two active jobs).
- [ ] Also test data refresh/removal, visible/enabled focus traversal in both directions, retained focus after reordering, a deliberately too-narrow negative overflow case against actual widget bounds, queued updates replacing stale work, and no profile writes throughout normal preview lifecycle. Exercise the same path for empty, long, unavailable, stale and pre-data states.
- [ ] **Step 2:** Run `cargo test --release --bin arcanix-preview` — fail.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run the full suite and `cargo fmt --check` — pass. Build `cargo build --release --bin arcanix-preview`. In a **fresh process**, measure cold start from entry through package load, compile, render, layout and first complete tiny-skia frame for the reference, excluding build time. Record method, platform and elapsed time in the commit message and PR as a **headless first-frame proxy**, not a visible-window measurement. Do not start a GUI for this check.
- [ ] **Step 5: Commit** `feat(plugin-ui): standalone preview and reference acceptance`.

---

## Spike result

On 2026-12-16, `cargo test --release --bin arcanix-gallery keyed_input_reorder -- --nocapture` (Linux, iced 0.14, tiny-skia) focused the second input B in [A, B] using stable numeric keys 0 and 1. After diffing the **same** keyed column tree to [B, A], a real keyboard update with `x` went to A, still at position 2. Focus was now A, and the keyed model values changed from A=`aa`, B=`bb` to A=`aax`, B=`bb`. The selection resolved independently by key 1 moved from position 2 to position 1 and remained B.

A same-length reorder does **not** make iced's internal input focus follow the key. Task 8's model-owned selection remains valid. Re-anchor focus by model key, never by widget position; keep editable inputs out of repeats. The gallery's live click/sort test also verifies the selected account and its two limit values survive a reorder.
