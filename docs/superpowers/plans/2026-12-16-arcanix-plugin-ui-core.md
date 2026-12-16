# Arcanix plugin UI — core (package, compiler, check, preview) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A plugin package with XML UI files, FTL strings and JSON fixtures is loaded, compiled, checked by `arcanix-check`, and rendered by a standalone `arcanix-preview` in both themes and ru/en/en-XA. The «Лимиты агентов» reference is rebuilt as a package and matches the gallery.

**Architecture:** New library module `src/plugin_ui/` with a pipeline: package files → bounded XML → typed template IR (registry-checked, expressions compiled once) → `View` (plain `Send` tree produced off the UI thread under a whole-render budget) → iced elements built with `ArcanixTheme` + `Localiser` on the UI thread. Local state and handlers run in the model; effects (`action`, `open`) are produced as values and, in this plan, only recorded by the preview. Two binaries use the same compiler: `arcanix-check` and `arcanix-preview`.

**Tech Stack:** Rust 2024, iced 0.14, roxmltree 0.21 (existing), fluent-bundle 0.16 (existing); new deps `minijinja = { version = "2", default-features = false, features = ["fuel"] }` (add only further features compilation proves necessary; never `builtins`, `debug`, `loader`, `macros`, `multi_template`) and `toml = "0.9"`.

**Spec:** `docs/superpowers/specs/2026-12-13-arcanix-plugin-ui-design.md` (phases 1–2 of «Order of work»).

**Out of scope (separate plan once shell code exists):** Shell spec amendment (lives in `razorbill`), tray adapter and Windows/Wayland popup spikes, `iced::daemon` multi-window, trusted frame in real windows, scheduler, RPC/snapshots, effect execution, forms/`secret`/`bind-value="settings.*"`, plugin theme variants, third-party translations, `grid`, `tabs`. The registry reserves these names so markup using them fails with a «not available in format 1.0 preview» diagnostic, not «unknown element».

## Global Constraints

- Work in `E:\Orca\Workspaces\DualBootHelper\arcanix-theme\iced-demo`. Test: `cargo test --release --target-dir target/test [<filter>]`. Never use `target/release`; never kill a running `arcanix-gallery`.
- Syntax: valid XML only. Attribute prefixes `expr-`, `on-`, `bind-`, `prop-` are reserved; a property is literal **or** `expr-`, never both. Roots: `<window format="1" kind="popup|window|settings">`, `<component format="1" name="…" props="name:type, …">`.
- Manifest `[ui] format = "1.0"`; root `format="1"`. Unsupported major or newer minor → load error. Unknown element/attribute names → errors.
- Rejected: namespaces, DTD, processing instructions, entities other than the XML five, `if` and `for` on one node, `for` without `key`.
- Limits (constants in `src/plugin_ui/limits.rs`): UI file 256 KiB, ≤ 64 UI files, UI total 2 MiB, XML ≤ 20 000 nodes, depth ≤ 32, ≤ 64 attributes per element, attribute ≤ 4 KiB, expression ≤ 1 KiB source and AST depth ≤ 32, data JSON depth ≤ 16 / array ≤ 1 000 / string ≤ 4 KiB / total ≤ 512 KiB, render budget 200 000 units, expanded nodes ≤ 5 000, output text ≤ 256 KiB, decoded image pixels per package ≤ 8 Mpx. The package as a whole goes through `theme::files::read_bounded` with one `Budget::limited(PACKAGE_LIMIT)` (`PACKAGE_LIMIT = 8 MiB`).
- Scopes: `data`, `local`, `settings`, `props`, loop variables, `theme` (mode, accent, levels). No shadowing: a loop variable or prop named like a root is an error. `settings.has('<field>')` is the only way to ask about a secret.
- minijinja: one long-lived `Environment::empty()`, `UndefinedBehavior::Strict`, fuel enabled, only our filters `percent`, `level`, `sort`, `round`, `default`, `length`. Localised formatting is done by elements, never filters.
- Diagnostics: every check code is a `DiagKind` variant with id `error-ui-<code>` and messages in both `src/i18n/en.ftl` and `ru.ftl` (existing tests enforce it). Codes are stable.
- Forbidden in the registry: Warning/Dialog/Scrim surfaces, `Icon::Warning`, confirm button styles. Theme icons allowed in templates: an explicit allow-list (all `Icon::ALL` except `Warning`).
- Data never becomes markup, a path, an icon id outside the allow-list, or SVG.
- Keep `tests/no_raw_styles.rs` and `tests/no_ui_literals.rs` green; `cargo fmt`.

## Review Focus

- A row is removed from `data.accounts` while it is selected, or two rows swap order → selection follows the key (next row, else none); no widget state is reused for the wrong row (Task 8 test `selection_follows_key`).
- `data` lacks a path a template uses (`a.plan` missing on one account), or the first snapshot has not arrived → that node shows the plugin error state / skeletons, the preview stays responsive, other windows unaffected (Task 6 `missing_path_is_error_state`, Task 9 `no_snapshot_shows_skeletons`).
- Expression `data.accounts | sort('name')` over 1 000 items inside a nested `for` of 1 000 → budget exhausted, error state, render returns in < 1 s (Task 6 `budget_stops_quadratic_loop`).
- Long translated text (en-XA) and long plugin names in `detail` rows → wraps/truncates inside the row bounds, no row height explosion (Task 10 `pseudo_fits_reference`).
- Handler `local.sort = 'bogus'` against `local-types` `"remaining|used"`, or an effect after a failing assignment → whole handler rolled back, no effect produced (Task 8 `handler_rolls_back`).

---

## Phase 1: Contract and package

### Task 1: DS amendment, reference package, failing examples, keyed-row spike

**Files:**
- Modify: `docs/superpowers/specs/2026-12-12-arcanix-design-system-design.md` («Договор для интерфейса плагинов»: templates are additive; `stack` = `column`; plugin variants extend the colour rule; trusted header; link the plugin UI spec).
- Create: `iced-demo/plugins/agent-limits/plugin.toml`, `ui/popup.xml`, `ui/components/account-row.xml`, `ui/components/limit.xml`, `languages/en/main.ftl`, `languages/ru/main.ftl`, `preview/default.json`, `preview/empty.json`, `preview/long.json`, `preview/error.json`, `preview/stale.json`, `icons/*.svg` (four logo tiles).
- Create: `iced-demo/plugins/broken/<case>/` packages, one per case: `vue-shorthand` (`@click`), `if-and-for`, `for-without-key`, `unknown-element`, `unknown-filter-unused-branch`, `component-cycle`, `missing-fluent-id`, `undeclared-local`, `two-effects`, `forbidden-style` (`surface="dialog"`), `shadowed-root` (`for="data in …"`), `newer-minor` (`format = "1.9"`), `dtd`, `secret-in-template` (`expr-text="settings.token"` where `token` is a secret field). Each has `expected.txt` with the one expected code.
- Create: `iced-demo/src/bin/arcanix-gallery/spike_keyed.rs` (`#[cfg(test)] mod spike_keyed;` in `main.rs`; same headless approach as `tests.rs`, no new deps) and a note at the end of the plan file with the result.

**Interfaces:**
- Produces: the reference package is the acceptance fixture for Tasks 4–10. `plugin.toml`:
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
  Fixture JSON shape: `{"data": {...}, "settings": {"display": "remaining"}, "clock": "2026-12-13T12:00:00Z", "locale": "ru", "tokens": {}}`; `data.accounts[]`: `id, name, plan?, logo, reset (UTC), used (0–100), level`; `data.selected`: `{name, limits: [{label-id | label, reset, used, level}]}`; `data.updated` (UTC).

- [ ] **Step 1:** Write the reference package by hand from `src/bin/arcanix-gallery/examples.rs` (same accounts, times, levels, texts; FTL ids `limits-remaining`, `limits-week`, `limits-reset` with `$time`). The popup uses `detail` rows, `for`/`key`, `expr-selected`, `on-click="local.selected = a.id"`, a `segments` bound to `local.sort`, and the selected account card with two `limit` components.
- [ ] **Step 2:** Write the broken packages and `expected.txt` files.
- [ ] **Step 3: Keyed-row spike.** In a `#[cfg(test)]` module build a `keyed_column` of two rows each holding a `text_input`, focus row B, swap the order, drive one update through the headless renderer, and record whether focus/value stayed with B. Record the outcome as `## Spike result` at the bottom of this plan; Task 8 relies on it (if state does not follow, rows hold no stateful widgets — already the spec rule).
- [ ] **Step 4:** Amend the DS spec section.
- [ ] **Step 5: Commit** `docs(plugin-ui): reference package, failing examples, DS amendment`.

## Phase 2: Loader, compiler, check, preview

### Task 2: Diagnostics, limits, manifest, package reader

**Files:**
- Create: `src/plugin_ui/mod.rs` (`pub mod plugin_ui` in `src/lib.rs`), `src/plugin_ui/limits.rs`, `src/plugin_ui/manifest.rs`, `src/plugin_ui/package.rs`, `src/plugin_ui/tests/mod.rs`.
- Modify: `src/theme/diag.rs` (new `DiagKind` variants), `src/i18n/en.ftl`, `src/i18n/ru.ftl`, `Cargo.toml` (`toml`).

**Interfaces:**
- Produces:
  ```rust
  pub struct Report { pub diag: Diagnostic, pub severity: Severity, pub file: String,
                      pub range: Option<std::ops::Range<usize>>, pub component_path: Vec<String>,
                      pub suggestion: Option<String> }
  pub enum Severity { Error, Warning, Observation }
  pub struct Manifest { pub id: String, pub publisher: String, pub version: String,
                        pub ui: UiSection, pub fields: Vec<FieldDecl> }
  pub struct UiSection { pub format: (u16, u16), pub popup: Option<String>,
                         pub windows: BTreeMap<String, String>, pub settings: Option<String>,
                         pub refresh: Option<Duration> }
  pub struct FieldDecl { pub key: String, pub kind: FieldKind /* Bool|Int|Float|Enum(Vec<String>)|Text|Secret */, pub default: Option<serde_json::Value> }
  pub struct PackageFiles { pub root: PathBuf, pub manifest: Manifest,
                            pub files: BTreeMap<String, Vec<u8>> /* rel path → bytes, all within one Budget */ }
  pub fn read_package(root: &Path) -> Result<PackageFiles, Vec<Report>>;
  pub const SUPPORTED: (u16, u16) = (1, 0);
  ```
  `variants` in `[ui]` parses but yields a `Warning` «not available in this preview» (reserved).

- [ ] **Step 1: Failing tests** in `src/plugin_ui/tests/mod.rs`: `reads_reference_package` (manifest id/publisher, popup path, `refresh == 300 s`, two fields, `token` is `Secret`); `refresh_minimum` (`"10s"` → error code `ui-refresh-too-short`); `newer_minor_rejected` (broken `newer-minor` → `ui-format-unsupported`); `escape_rejected` (`popup = "../x.xml"` → `DiagKind::FileEscape`); `package_budget_shared` (temp package with UI files totalling > 2 MiB → `ui-limit`); `component_name_one_segment` (`components/a/b.xml` → error).
- [ ] **Step 2:** Run `cargo test --release --target-dir target/test --lib plugin_ui` — fail.
- [ ] **Step 3:** Implement. Walk only `ui/`, `ui/components/`, `preview/`, `languages/<tag>/`, `icons/` (bounded, non-recursive below these); every read via `read_bounded` with one shared `Budget`.
- [ ] **Step 4:** Run `--lib plugin_ui`, then the full suite (FTL coverage tests) — pass.
- [ ] **Step 5: Commit** `feat(plugin-ui): manifest, package reader, diagnostics`.

### Task 3: Bounded XML and element registry

**Files:**
- Create: `src/plugin_ui/xml.rs`, `src/plugin_ui/registry.rs`.

**Interfaces:**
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
  ```
  Registry v1: `column row card list scroll spacer divider text icon image value meter progress time badge skeleton detail button toggle checkbox segments select slider input`; reserved: `grid tabs secret header slot`. Common attributes: `if else-if else for key gap(s|m|l) padding(s|m|l) align fill`. Text properties: `text | text-id (+ text-args) | expr-text`. `button variant`: `glow|primary|secondary|quiet`. Comments and whitespace text are dropped; any other text content is an error (text goes through attributes).

- [ ] **Step 1: Failing tests:** `xml_rejects` table over broken `vue-shorthand`, `dtd`, a namespaced attribute, `&custom;`, depth 33, 65 attributes, 4 097-byte attribute → expected codes; `xml_ranges` (range of `expr-title` value in `popup.xml` slices back to the source text); `registry_unique_and_reserved` (no duplicate names; no attribute starts with a reserved prefix; `grid` is `reserved`); `xsd_and_llms_up_to_date` (`xsd()` equals `plugins/schema/arcanix-ui-1.xsd`, `llms_txt()` equals `plugins/schema/llms.txt`; the llms text contains the Vue → Arcanix table from the spec).
- [ ] **Step 2:** Run `--lib plugin_ui` — fail.
- [ ] **Step 3:** Implement; generate and commit `plugins/schema/arcanix-ui-1.xsd` and `plugins/schema/llms.txt` (written by `arcanix-check --emit-schema <dir>` in Task 7; until then a test-only writer behind `UPDATE_SCHEMA=1`).
- [ ] **Step 4:** Run — pass.
- [ ] **Step 5: Commit** `feat(plugin-ui): bounded XML and element registry`.

### Task 4: Expressions and handler grammar

**Files:**
- Create: `src/plugin_ui/expr.rs`, `src/plugin_ui/handler.rs`; `Cargo.toml` (`minijinja`).

**Interfaces:**
- Produces:
  ```rust
  pub struct Exprs { /* one Environment<'static>, compiled expressions by id */ }
  pub struct ExprId(u32);
  impl Exprs {
      pub fn new() -> Self;
      pub fn compile(&mut self, src: &str, roots: &[&str]) -> Result<ExprId, ExprError>; // checks roots & filters statically
      pub fn eval(&self, id: ExprId, ctx: &serde_json::Value, fuel: &mut RenderBudget) -> Result<serde_json::Value, ExprError>;
  }
  pub struct ExprError { pub code: &'static str, pub offset: Option<usize>, pub suggestion: Option<String> }
  pub struct RenderBudget { pub left: u64 } // whole-render budget, units; fuel consumed is charged here

  pub struct Handler { pub assigns: Vec<(String /*local key*/, ExprId)>, pub effect: Option<EffectSpec> }
  pub enum EffectSpec { Action { id: String, args: Vec<ExprId> }, Open { window: String } }
  pub fn parse_handler(src: &str, exprs: &mut Exprs, roots: &[&str]) -> Result<Handler, ExprError>;
  ```
  Static root check: walk the compiled AST names (or, if minijinja does not expose it, `Expression::undeclared_variables(false)`) and reject anything not in `roots`; unknown filters fail at compile. Filters: `percent(x, max=100)`, `level(x, thresholds=[warn, critical])` → `"ok"|"warn"|"critical"`, `sort(list, key)` (scalar key, list ≤ 1 000, charges `n log n` units), `round(x, digits=0)`, `default(x, v)`, `length(x)`. `settings.has(name)` is a function `has` on a settings object exposing only booleans for secret fields.

- [ ] **Step 1: Failing tests:** `expr_unknown_filter` (`a | upper` → `ui-expr-filter`, suggestion none); `expr_unknown_root` (`dta.x` → `ui-expr-root`, suggestion `data`); `expr_strict_undefined` (`data.missing` on `{}` → error, not empty string); `expr_fuel` (`range`-free deep nested `sort` over 1 000 items with budget 1 000 → `ui-budget`); `filters_values` (`77 | level([50, 20])` → `"ok"`, `10 | level([50,20])` → `"critical"` — thresholds mean remaining percent; `0.774 | percent(1) | round` → `77`); `handler_grammar` table: `"local.a = 1; local.b = local.a + 1; action('x', a.id)"` ok; `"action('x'); open('y')"` → `ui-handler-two-effects`; `"open('y'); local.a = 1"` → `ui-handler-effect-not-last`; `"local.a = 'a;b'"` keeps the quoted semicolon; `"data.x = 1"` → `ui-handler-assign-target`.
- [ ] **Step 2:** Run `--lib plugin_ui::tests::expr` and `::handler` — fail.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run — pass.
- [ ] **Step 5: Commit** `feat(plugin-ui): expressions, filters, handler grammar`.

### Task 5: Compiler to template IR

**Files:**
- Create: `src/plugin_ui/compile.rs`, `src/plugin_ui/strings.rs`.
- Modify: `src/i18n/mod.rs` (`pub fn chain(&self) -> Vec<Tag>` on `Localiser`; `pub(crate)` access to the untrusted filter `packs::filter(src, false)`).

**Interfaces:**
- Consumes: Tasks 2–4.
- Produces:
  ```rust
  pub struct Package { pub manifest: Manifest, pub windows: BTreeMap<String /*"popup"|name|"settings"*/, Template>,
                       pub components: BTreeMap<String, Template>, pub strings: PluginStrings,
                       pub exprs: Exprs, pub fixtures: BTreeMap<String, Fixture>, pub images: ImageTable }
  pub fn compile(files: PackageFiles) -> (Option<Package>, Vec<Report>);
  pub struct Template { pub kind: WindowKind /* Popup|Window|Settings|Component */, pub root: TNode,
                        pub local: Vec<LocalDecl>, pub props: Vec<(String, PropType)> }
  pub struct LocalDecl { pub key: String, pub ty: LocalType /* String|Number|Bool|Enum(Vec<String>) */, pub init: serde_json::Value }
  pub enum TNode {
      El { spec: &'static ElementSpec, props: Vec<(&'static str, Prop)>, events: Vec<(&'static str, Handler)>, children: Vec<TNode>, range: Range<usize> },
      If { branches: Vec<(Option<ExprId>, TNode)> },
      For { var: String, list: ExprId, key: ExprId, body: Box<TNode> },
      Call { component: String, props: Vec<(String, ExprId)>, range: Range<usize> },
  }
  pub enum Prop { Lit(serde_json::Value), Expr(ExprId), Text(TextSrc) }
  pub enum TextSrc { Lit(String), Id { id: String, args: Vec<(String, ExprId)> }, Expr(ExprId) }
  pub struct PluginStrings { /* per tag: FluentResource filtered as untrusted; arg schema from en */ }
  impl PluginStrings { pub fn t(&self, l: &Localiser, id: &str, args: &[(&str, Arg)]) -> String; pub fn has(&self, id: &str) -> bool; }
  pub struct Fixture { pub data: Option<serde_json::Value>, pub settings: serde_json::Value, pub clock: SystemTime, pub locale: Option<String>, pub tokens: serde_json::Value }
  ```
  Checks (each its own code): unknown element/attribute; reserved element; literal+`expr-` on one property; `if`+`for`; `for` without `key`; `else`/`else-if` not after `if`; component unknown/cycle (DFS over `Call`); prop missing/unknown/type; `local` key undeclared or initial value not matching `local-types`; handler assigns to undeclared key; `action` id not of form `[a-z0-9-]{1,64}`; `open` target not a manifest window; `text-id` missing in `en` FTL or args not matching en schema; secret field referenced as `settings.<secret>`; `bind-value="settings.*"` outside settings (reserved in this plan → `ui-reserved`); `bind-value` inside `for`; icon not in allow-list; image not a package path; forbidden style names. `PluginStrings::t` looks up the plugin scope only (never app messages), per tag of `l.chain()`, and falls back to the id.

- [ ] **Step 1: Failing tests:** `compiles_reference` (no errors; popup has one `For` over `data.accounts` with key `a.id`; two components); `broken_examples` iterates `plugins/broken/*` and asserts exactly the code in `expected.txt` is reported at least once and no `Error` is reported for `agent-limits`; `plugin_strings_isolated` (plugin `en.ftl` defining `nav-menu` does not change `Localiser::t("nav-menu")`, and `PluginStrings::t(l, "nav-menu")` returns the plugin text; ru falls back to en per id).
- [ ] **Step 2:** Run — fail.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `--lib plugin_ui` and full suite — pass.
- [ ] **Step 5: Commit** `feat(plugin-ui): template compiler and plugin strings`.

### Task 6: Render to `View` under a whole-render budget

**Files:**
- Create: `src/plugin_ui/render.rs`.

**Interfaces:**
- Consumes: `Package`, `Template`, `Exprs::eval`.
- Produces:
  ```rust
  pub struct Scope<'a> { pub data: Option<&'a Value>, pub local: &'a Value, pub settings: &'a Value, pub theme: &'a Value }
  pub fn render(pkg: &Package, window: &str, scope: &Scope) -> View;   // Send, no iced types
  pub enum View { Ready(VNode), Loading(VNode /* skeleton version of the root */), Error(Report) }
  pub struct VNode { pub el: &'static str, pub props: BTreeMap<&'static str, Value>, pub text: Option<VText>,
                     pub events: Vec<(&'static str, HandlerRef)>, pub key: Option<String>, pub children: Vec<VNode> }
  pub enum VText { Lit(String), Id { id: String, args: Vec<(String, Value)> } }
  pub struct HandlerRef { pub template: String, pub path: Vec<u32>, pub loop_vars: Value /* captured scope for the handler */ }
  ```
  Charge before every loop iteration, component call, expression (its fuel), sort and text append; abort on expanded nodes > 5 000 or text > 256 KiB. `data == None` → `Loading` (skeleton elements replace content-bearing nodes; no expression over `data` evaluated). Duplicate or non-string `key` among siblings → `Error(ui-key)`. Data limits (depth/array/string/total) checked once per snapshot by `pub fn check_data(v: &Value) -> Result<(), Report>`.

- [ ] **Step 1: Failing tests:** `renders_reference_default` (fixture `default`: 4 `detail` nodes keyed `codex, claude, antigravity, copilot`; Claude row `selected == true` for initial `local.selected = "claude"`); `missing_path_is_error_state` (remove `plan` from one account in a template that uses `a.plan` without `default` → `View::Error` with code `ui-expr-undefined`); `no_snapshot_loading` (`data: None` → `View::Loading`, no expression evaluated — assert via a counting `Exprs` hook); `budget_stops_quadratic_loop` (synthetic template, nested `for` 1 000×1 000 → `View::Error(ui-budget)` in < 1 s); `duplicate_key` → `ui-key`; `data_limits` (depth 17 → rejected); `render_is_send` (`fn assert_send<T: Send>()` on `View`).
- [ ] **Step 2:** Run — fail.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run — pass.
- [ ] **Step 5: Commit** `feat(plugin-ui): budgeted render to view model`.

### Task 7: `arcanix-check`

**Files:**
- Create: `src/bin/arcanix-check.rs`, `src/plugin_ui/check.rs`.

**Interfaces:**
- Consumes: `read_package`, `compile`, `render`.
- Produces: `pub fn check(root: &Path) -> Vec<Report>` — compile, then render every window against every fixture (fixture-dependent problems become `Observation`s, e.g. a path missing in one fixture). CLI: `arcanix-check <dir> [--json] [--lang en|ru]`, `arcanix-check --emit-schema <out-dir>`. Text line format: `<severity> <code> <file>:<line>:<col> [<component path>] <message>[ (did you mean <x>?)]`. JSON: array of `{code, severity, file, line, col, end_line, end_col, path, message, suggestion}`. Exit code 1 if any `Error`, else 0. Messages via `Localiser` (`--lang`, default from OS).

- [ ] **Step 1: Failing tests** (integration test `tests/arcanix_check.rs` running the built binary via `env!("CARGO_BIN_EXE_arcanix-check")`): `check_reference_clean` (exit 0, empty stdout); `check_broken_json` (for each broken package, `--json` output parses and contains the expected code with a line ≥ 1; exit 1); `check_did_you_mean` (`dta.x` → suggestion `data`); `emit_schema_matches_committed`.
- [ ] **Step 2:** Run `cargo test --release --target-dir target/test --test arcanix_check` — fail.
- [ ] **Step 3:** Implement; line/col from byte ranges.
- [ ] **Step 4:** Run — pass.
- [ ] **Step 5: Commit** `feat(plugin-ui): arcanix-check CLI`.

### Task 8: Local state, gestures and effects

**Files:**
- Create: `src/plugin_ui/state.rs`.

**Interfaces:**
- Consumes: `Template.local`, `Handler`, `HandlerRef`.
- Produces:
  ```rust
  pub struct WindowState { pub local: Value, pub focus: Option<FocusKey>, pub revision: u64 }
  pub struct FocusKey { pub path: Vec<u32>, pub key: Option<String> }
  pub struct Gesture { pub element: FocusKey } // no Clone/Copy; created only from a completed press+release on the same element; `run` consumes it
  pub enum Effect { Action { id: String, args: Vec<Value>, row: Option<String>, revision: u64 }, Open { window: String } }
  impl WindowState {
      pub fn new(t: &Template) -> Self;
      pub fn run(&mut self, pkg: &Package, h: &HandlerRef, gesture: Option<Gesture>, data_revision: u64) -> Result<Option<Effect>, Report>;
      pub fn on_data(&mut self, pkg: &Package, window: &str, view: &View); // re-anchors selection/focus by key
  }
  ```
  `run` applies assignments on a copy, type-checks against `local-types`, commits only if all succeed; an effect is returned only when `gesture` is `Some` and the row key still exists in the current view. Selection is whatever `local.<key>` holds; `on_data` moves a selection whose key vanished to the next row (by previous index), else `null`.

- [ ] **Step 1: Failing tests:** `handler_rolls_back` (`local.sort = 'bogus'` → error, `local` unchanged, no effect); `effect_needs_gesture` (`run(.., None, ..)` with `action(...)` → assignments applied, effect `None`); `selection_follows_key` (select `claude`, new data without `claude` → selection `antigravity`; reorder rows → selection stays `claude`); `stale_row_no_effect` (row removed between press and run → `None`).
- [ ] **Step 2:** Run — fail.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run — pass.
- [ ] **Step 5: Commit** `feat(plugin-ui): local state, gestures, effects`.

### Task 9: iced renderer for `View`

**Files:**
- Create: `src/plugin_ui/view.rs`.
- Modify: `src/theme/widget.rs` only if a needed building block is private (make it `pub(crate)`; no new raw styles — `tests/no_raw_styles.rs`).

**Interfaces:**
- Consumes: `View`, `PluginStrings`, `Localiser`, `ArcanixTheme`, `ImageTable`, `WindowState`.
- Produces:
  ```rust
  #[derive(Clone, Debug)]
  pub enum UiMsg { Press(FocusKey), Release(FocusKey), Input(FocusKey, Value) }
  pub struct Ctx<'a> { pub theme: &'a ArcanixTheme, pub l: &'a Localiser, pub strings: &'a PluginStrings,
                       pub images: &'a ImageTable, pub state: &'a WindowState, pub now: SystemTime }
  pub fn element<'a, M: Clone + 'a>(view: &'a View, cx: Ctx<'a>, map: impl Fn(UiMsg) -> M + Clone + 'a) -> iced::Element<'a, M, ArcanixTheme>;
  ```
  Mapping uses existing building blocks only: `t.text(role, …)`, `t.icon`, `press` (variants `glow→Glow, primary→Primary, secondary→Secondary, quiet→Ghost`), `segments`, `slider`, `toggle`, `checkbox`, `progress_bar` with `level` class, `backdrop(t, "card", …)` for `card`, `keyed_column` for `for` output. `detail` reproduces the gallery row from `examples.rs` (tile 24, title + secondary, `TIME_WIDTH` wrapping time column, bar 56, percent 40, chevron, `Row(selected)` class). `time` formats with `l.until/ago/duration` from `now`; `value format="percent"` uses `l.number("format-percent", …)`. `Loading` renders `skeleton`s; `Error` renders a fixed shell error card (`ui-error-state` text, no plugin text). Gap tokens: `s=6, m=8, l=14` read from theme `space.*` where present.

- [ ] **Step 1: Failing tests** (headless, `test_renderer` pattern from `src/bin/arcanix-gallery/tests.rs`): `view_builds_every_element` (a synthetic package using each non-reserved element builds without panic in both themes); `press_release_same_element` (simulated press on row A, release on row B → no `Release` for A is turned into a gesture); `no_snapshot_shows_skeletons`.
- [ ] **Step 2:** Run — fail.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run — pass.
- [ ] **Step 5: Commit** `feat(plugin-ui): iced renderer for templates`.

### Task 10: `arcanix-preview` and reference acceptance

**Files:**
- Create: `src/bin/arcanix-preview/main.rs`, `src/bin/arcanix-preview/tests.rs`.
- Modify: `src/i18n/mod.rs` — expose en-XA outside `cfg(test)` as `Localiser::pseudo(packs)` (developer feature, spec «Preview»); add preview UI strings to `en.ftl`/`ru.ftl`.

**Interfaces:**
- Consumes: everything above.
- Produces: `arcanix-preview <dir> [--window popup] [--fixture default]`. Borderless resizable window (same grips as the gallery), left: rendered window inside a preview-only frame that imitates the trusted header (icon, plugin name, publisher, «плагин» marker); right: controls — window, fixture (`default/empty/long/error/stale`), theme (`arcanix`/`arcanix-light`), language (`ru/en/en-XA`), «Эффекты» log listing produced `Effect`s (never executed), diagnostics list from `check`. Fixed clock from the fixture. Rendering runs through `Task::perform` on the thread pool with a generation counter; stale results are dropped. Never writes the profile.

- [ ] **Step 1: Failing tests:** `reference_matches_gallery` (headless screenshot of the preview popup area, fixture `default`, ru, both themes, 380 px wide, vs a screenshot of the gallery example panel with the demo header cropped — per-channel difference ≤ 8 on ≥ 99 % of pixels; builder may tighten); `selection_and_sort` (simulate click on Codex row → selected; switch `segments` to «used» → order changes, selection stays Codex); `language_switch_keeps_state` (ru → en keeps `local` and focus); `pseudo_fits_reference` (en-XA: every `detail` row height equals the ru row height ± 1 line; no text node exceeds its bounds — reuse the gallery overflow helper); `effects_logged_not_run` (click producing `action('load-details', …)` appends to the log; no process spawned, no file written — assert the temp profile dir stays empty); `stale_render_dropped` (two renders with generations 1, 2 completing 2 then 1 → model shows 2).
- [ ] **Step 2:** Run `cargo test --release --target-dir target/test --bin arcanix-preview` — fail.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run the full suite and `cargo fmt --check` — pass. Build `cargo build --release --target-dir target/test --bin arcanix-preview` and record cold start time (window visible) for the reference in the commit message.
- [ ] **Step 5: Commit** `feat(plugin-ui): standalone preview and reference acceptance`.

---

## Spike result

(Filled in by Task 1, Step 3.)
