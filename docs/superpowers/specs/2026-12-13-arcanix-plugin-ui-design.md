# Arcanix plugin UI (declarative markup)

Status: draft 2026-12-13, revised after review (`plugin-ui-review.md`, 19
findings). Attribute syntax decided 2026-12-16 (Markup → Syntax).

Builds on:
- **Shell** `razorbill/docs/superpowers/specs/2026-12-11-desktop-shell-design.md`
  (`plugin.state` / `plugin.invoke`, stdio or Wasm, manifest `fields`, secrets in
  the OS store, Apply/Cancel/Reset, presets, call and memory limits, lifecycle);
- **DS** `2026-12-12-arcanix-design-system-design.md`, «Договор для интерфейса
  плагинов» (element vocabulary, colour rules, no look-alike shell dialogs);
- **Themes** `2026-12-13-arcanix-themes-design.md` (tokens, variants, contrast,
  file budgets, asset rules);
- **I18n** `2026-12-13-arcanix-i18n-design.md` (Fluent, chains, untrusted FTL).

## Why

Arcanix aims to be a universal PC customisation tool built from plugins and
themes. Plugins need their own settings layouts and their own windows — e.g. a
tray plugin opens a popup on left click, like the «Arcanix · Лимиты агентов»
reference in the gallery. The system should be as flexible as possible for
plugin authors (people and coding agents) while every plugin looks native in
any theme, opens instantly, and cannot impersonate the shell.

## Goals

- Plugins describe windows declaratively in package files; the shell renders
  them with iced and the active theme. No plugin code runs to show a window.
- Three window kinds in v1: tray popup, regular window, settings layout.
- Live data, local interactivity, inputs, localisation.
- Plugin visual variants derived from the active theme.
- Authoring that people and agents get right first time: familiar syntax, one
  element registry, a checker with precise errors, a preview with fake data.

## Non-goals (v1)

- Desktop widgets and overlays (`kind` reserved).
- UI subtrees from plugin code (`slot` reserved).
- Free-form canvas; charts later as elements (`chart`, `sparkline`).
- Plugins opening windows without a user gesture.
- Partial data patches (full snapshots only; `dataPatch` reserved).
- Plugin-side validation of form fields (`validate` reserved; see Forms).
- Editable inputs inside repeated (`for`) rows.
- Accessible names (iced 0.14 has no accessibility API).
- Guarantees about windows outside the shell (a process plugin can always open
  its own OS windows; the shell only vouches for what it draws).

## Anti-goals

- A plugin surface can pass for a shell dialog or confirm a real operation.
- Plugin data changes window structure (markup injection).
- A tray popup waits for the plugin before showing anything.
- A purely local click round-trips through the plugin.
- A theme switch leaves a plugin in old colours.
- A secret reaches templates, local state, previews, caches or diagnostics.

## Approaches considered

1. **Tree from code** (old shell contract only): every click is a process call,
   popups wait for the process, nothing is checked ahead of time.
2. **Adaptive Cards**: known format, but verbose JSON, weak layout, most Arcanix
   elements would be extensions.
3. **Own Vue-like markup with minijinja expressions** — **chosen by the owner**.
   Familiar conventions, compact, structure fixed by the file. Renderer, theme
   binding and checks must be written for iced in every option; only the syntax
   is ours and it borrows.
4. Jinja2 rendering text then parsed: rejected (injection, bad error positions).

## Relation to the existing contract (replacement table)

The UI templates are **additive**. Shell and DS are amended, not replaced:

| Existing | After this spec |
| --- | --- |
| `plugin.state` returns elements + actions | Still valid for simple surfaces (tray menu, tray icon overlay, compact rows). New optional fields: `data` (JSON for templates), `tokens` (variants). `actions` stays the single allow-list of invocable ids. |
| `plugin.invoke` returns new state **or** one typed request | Unchanged; mutually exclusive. |
| DS elements `list/row/card/stack/text/icon/value/meter/time/select/action/detail` | All remain as template elements (`stack` = `column`). Levels `ok/warn/critical/neutral/accent` kept. |
| DS «no colours except level and brand accent» | Extended by plugin variants (below), DS amended in the same change. |
| Timer `countdown` by id | Template `time` element may reference a timer id. |
| Plugins without UI files | Behave exactly as today. |

Versioning: the RPC version stays as in Shell. The manifest declares
`ui.format = "1.0"` (major.minor); each UI file root carries `format="1"`
(major). Load fails before start if the major is unsupported or the minor is
newer than supported. Inside a supported version unknown element/attribute
names are errors; unknown RPC display fields are still ignored (Shell rule).
Schemas and identical stdio/Wasm fixtures (including an old package without UI,
an unsupported minor and an unknown action) ship with the SDK. Shell and DS
text are updated in the same commit as this spec is accepted.

## Package layout

```
plugin.toml
ui/
  popup.xml               kind="popup"   (optional)
  <name>.xml              kind="window"  (optional, several)
  settings.xml            kind="settings" (optional)
  components/<name>.xml   reusable components
preview/<name>.json       fixtures: data, settings, clock, locale (optional)
languages/<tag>/*.ftl     plugin strings (en required)
```

```toml
[ui]
format = "1.0"
popup = "ui/popup.xml"
windows = { main = "ui/main.xml" }
settings = "ui/settings.xml"
refresh = "5m"            # minimum 30 s; see Data flow
variants = { surface = { card = "raised" }, button = { pill = "secondary" } }  # name = parent
```

**One package budget** covers UI files, components, fixtures, FTL, images and
icons: read through `files.rs` (`plain` on every component, `read_bounded`,
`Budget::limited`), ZIP rules from Shell. Component names are one safe path
segment. Builder picks numbers; starting points: 256 KiB per UI file, 64 UI
files, 2 MiB UI total; XML ≤ 20 000 nodes, depth ≤ 32, ≤ 64 attributes per
element, attribute ≤ 4 KiB. Images: total decoded pixels per package bounded
(e.g. 8 Mpx), SVG render size bounded, decoded on demand, shared between
windows, freed on unload. Image and icon references are literal package paths
or ids from a declared list; data never becomes a path or SVG.

## Markup

### Syntax (decided 2026-12-16: XML-valid long names)

Files are plain, valid XML parsed by `roxmltree` (already a dependency). Vue's
short forms (`@click`, `:value`) are not valid XML, so each Vue directive maps to
a long attribute name with a fixed prefix:

| Vue | Arcanix | Meaning |
| --- | --- | --- |
| `:value="x"` | `expr-value="x"` | attribute computed by an expression |
| `@click="…"` | `on-click="…"` | event handler (see Local state and gestures) |
| `v-model="x"` | `bind-value="x"` | two-way binding to `settings.*` or `local.*` |
| `v-if` / `v-else-if` / `v-else` | `if` / `else-if` / `else="true"` | conditionals |
| `v-for` + `:key` | `for` + `key` | repetition |
| component prop `:account="a"` | `prop-account="a"` | component props (expression) |

The prefixes `expr-`, `on-`, `bind-` and `prop-` are reserved: no element may
declare a plain attribute starting with them. A property is given either as a
literal (`title="…"`) or with `expr-` (`expr-title="…"`), never both. Standard
XML editors and the generated XSD give checking and completion with no custom
extension; `llms.txt` lists the Vue → Arcanix table above for agents.

### Rules

- One root per file: `<window format="1" kind="…">` for windows,
  `<component format="1" name="…" props="account:object, compact:bool">`
  for components.
- Text attributes are mutually exclusive per property: `text="literal"`,
  `text-id="limits-title"` (Fluent id, literal only) with optional
  `text-args='{"n": "data.count"}'`, or `expr-text="expression"`. No mixed
  interpolation in v1.
- `for="a in data.accounts"` with required `key="a.id"` (non-empty, unique
  among siblings, string); `if`, `else-if`, `else="true"` on adjacent siblings
  (comments and whitespace ignored); `if` and `for` never on the same node.
- XML escaping applies inside expressions (`&lt;`, `&amp;`, quotes). The file
  is parsed exactly once; positions come from the attribute's source range,
  with an offset map after entity decoding (or the whole attribute is
  reported).
- Namespaces, DTD, entities other than the XML five: rejected.

### Scopes

Expressions see exactly these roots, no shadowing:
`data` (last accepted snapshot), `local` (window state), `settings` (saved
snapshot; in the settings layout, the shell's draft), `props` (component),
loop variables, `theme` (read-only semantic values: mode, accent, levels).
Secrets are never in any scope; a template may only ask
`settings.has('token')`.

### Expressions

minijinja, pinned version, `Environment::empty()`, strict undefined, the
`fuel` feature, no loaders, no object methods, no `debug`, only our filters,
values are JSON. Expressions are compiled once at load (length and depth
bounded); a typo in a filter or root fails `arcanix check` even in an unused
branch. One long-lived `Environment`, independent of package caches.

Pure filters run in the VM: `percent`, `level(thresholds)`, `sort(key)`
(scalar key, bounded list), `round`, `default`, `length`. **Localised
formatting is not a filter**: elements take typed values and the renderer
formats them with the UI-side `Localiser` (`Localiser` is not `Send`/`Sync`,
filters must be). E.g. `<time expr-at="data.reset" mode="until"/>`,
`<value expr-number="a.used" format="percent"/>`.

**Whole-render budget**: one counter per render charged *before* every loop
iteration, component call, expression evaluation (its fuel), sort and text
append; plus limits on expanded nodes and output text. Component graph is
checked for cycles at load. Rendering of the view model happens off the UI
thread with a bounded queue; stale results are dropped. Exceeding a limit
shows the plugin's error state.

### Elements (v1)

One **element registry** (names, attributes, types, required/default,
allowed children, events, version) generates the XSD, the reference docs,
`llms.txt` and the checker.

- Layout: `column`, `row`, `card`, `list`, `scroll`, `spacer`, `divider`,
  `grid` (fixed columns). Gap/padding/align/fill as theme tokens
  (`gap="s|m|l"`), not pixels.
- Content: `text` (role title/body/caption/strong, `tone="secondary"`),
  `icon` (package or allowed theme icon), `image`, `value`, `meter`
  (label, caption, value 0…100, level ok/warn/critical/neutral/accent),
  `progress`, `time` (relative/countdown, timer id or absolute UTC),
  `badge`, `skeleton`.
- Rows: `detail` — the compact row preset of the reference: leading tile,
  title + secondary text, trailing wrapping time column, bar, percent,
  chevron, selected state, `on-click`. Widths come from theme tokens.
- Input: `button` (theme variants glow/primary/secondary/quiet(=Ghost) and
  plugin variants), `toggle`, `checkbox`, `segments`, `select`, `slider`,
  `input` (text/number). No `secret` element (see Forms).
- `header` is drawn by the shell (see Trusted frame).
- `tabs` comes after the reference works.

Forbidden in the registry: Warning/Dialog/Scrim styles, the danger icon,
confirm-button styles. Theme icons are exposed through an allow-list.

## Window kinds and the trusted frame

- **Trusted frame**: every plugin window has a shell-drawn header outside the
  template area: plugin icon, plugin name, publisher id, «plugin» marker,
  time/refresh and close where applicable. Bidi-isolated, length-bounded,
  cannot be overlapped; template content is clipped to its area. Real
  confirmations are always shell dialogs (block background, own focus,
  show the actual target, return focus).
- **popup**: opened by left click on the tray icon. Tray adapter contract
  returns the activation, optional icon rect/point, screen, scale and work
  area. Windows: `Shell_NotifyIconGetRect`, tested at 100/150/200 % DPI,
  negative coordinates, screen edges, hidden icons, Explorer restart.
  Linux: anchor only where the host gives a position; otherwise the popup
  opens as a small regular window near the pointer/centre; no tray → command
  in the shell. Width bounded, height computed from layout before showing,
  clamped to the work area with scrolling. Closes on focus loss (not to its
  own menus or a shell dialog) or Esc.
- **window**: themed, movable, resizable, size remembered per plugin+name.
  One instance per (plugin, name); opening again focuses it.
- **settings**: lays out the «Параметры» part of the plugin's settings page.
  Search, presets, security, system fields and Apply/Cancel/Reset stay
  shell-owned. Fields not placed by the layout remain reachable through the
  generated form; a broken layout falls back to the generated form.
- Multi-window: the shell moves to `iced::daemon` (`view(state, window::Id)`).
  A window table keeps owner, name, kind, size, scale, initiator. Messages
  carry the window id; focus scans and focus operations are scoped to the
  window (or its modal layer). Tab/Shift+Tab over visible enabled elements,
  Enter/Space activate once, arrows move selection, Esc closes the innermost
  thing first, focus returns to the initiator. Closing the last window keeps
  the tray.

## Local state and gestures

```xml
<window format="1" kind="popup"
        local='{"selected": "claude", "sort": "remaining"}'
        local-types='{"selected": "string", "sort": "remaining|used"}'>
  <list>
    <detail for="a in data.accounts | sort(local.sort)" key="a.id"
            expr-selected="local.selected == a.id"
            on-click="local.selected = a.id; action('load-details', a.id)"
            expr-title="a.name" ... />
  </list>
</window>
```

- `local` keys and types are declared; initial values are literals; one
  instance per logical window, kept across popup reopen, keyed by plugin
  version and preset, cleared on disable/incompatible reload.
- Handler grammar (own parser, quote/escape aware): zero or more
  `local.<key> = <expression>` followed by **at most one effect**:
  `action('<id>', args…)` or `open('<window name>')`. Assignments run in order
  on a copy; any error rolls back the whole handler; the effect is sent only
  after success.
- An effect needs a one-shot permission from one completed user gesture
  (press+release on the same element; no key auto-repeat, timers, loads,
  re-render or RPC answers). Before sending, the shell re-checks package hash,
  generation, window instance, data revision and the row key. `action` ids
  must be in the current `actions` list with a valid argument schema; `open`
  targets are manifest window names. Global limits on open windows and queued
  invokes.
- Keyed rows: selection and focus are stored in the model by key, not in the
  widget tree; repeated rows hold no editable inputs in v1. Removing the
  selected row clears or moves selection (defined: next row, else none).

## Data flow

- Full snapshots only. `plugin.state` may return `data` and `tokens`
  alongside elements and actions; `invoke` returns new state or a request.
- One serial queue per plugin; duplicate state requests are merged; answers
  are accepted atomically only for the current generation, preset and
  revision; a late `state` never overwrites a newer `invoke` result.
- Limits: data JSON depth, keys, array length, string length, and the
  serialised next request (with theme and settings context) must fit the
  Shell 1 MiB message limit with headroom.
- One shell scheduler owns calls: plugin activity and consent, tray display,
  network rules, minimum interval, pause and retry after errors. Opening a
  window, waking up and Apply are merged into one call; no call on settings
  page open; nothing before consent. `ui.refresh` is a request, not a
  guarantee.
- Window opens immediately from the last accepted snapshot; before the first
  one: a loading state (skeletons), not evaluation of missing paths. Empty
  list, stale snapshot (mark) and error-without-data are distinct states.
- Time: `time` elements tick from a shell timer source (the thread-pool
  backend has no `every`; use a dedicated timer), only for visible windows,
  at minute/second boundaries as needed; absolute UTC instants.

## Forms

- `bind-value="settings.<field>"` only inside the settings layout. Type,
  range, step, enum (by value) and required come from manifest `fields`; the
  shell validates. Drafts live in the shell until Apply; Cancel/Reset per
  Shell. Defined: empty/intermediate number text, duplicate bindings (error),
  hidden required fields (error in check).
- Secrets: a shell-owned secure input element (`<secret field="token"/>`)
  writes straight to the OS store; templates see only `settings.has(...)`.
- `bind-value="local.<key>"` for non-settings inputs (search, filters) in
  popups and windows.
- No `action`/`open` from the settings layout; no plugin-side validation in
  v1. A later «Проверить подключение» is an explicit, user-triggered,
  typed operation with timeout and revision binding (out of scope).

## Plugin theme variants

- Manifest declares each variant with a typed parent (`card = "raised"`).
  Until values arrive, and whenever they are rejected, the parent of the
  **current** theme is used, so a theme switch is instant.
- The plugin computes values from resolved theme tokens passed in context
  (Shell context gains the resolved tokens of the allowed families) and
  returns them in `tokens`. Accepted only for the current theme hash,
  generation and revision; stale answers are dropped. Recomputation is a
  separate, debounced request, not a data refresh.
- Families: surface (fill, gradient wash as in themes `Surface::Wash`,
  border, radius, shadow), button variant (all states), window background.
  Stored in a per-plugin style table; the base theme is never mutated.
  Validated with theme rules: types, contrast after composition ≥ 4.5:1 text
  and ≥ 3:1 graphics on the effective background; gradients are checked at
  their stops; failures fall back to the parent with a diagnostic.
- Reserved shell styles (dialog, danger, confirm, trusted frame) cannot be
  parents or names.
- Preview and `check` never call the plugin: fixtures may include `tokens`.

## Localisation

- Plugin strings live in its own scope keyed by package identity (publisher
  + plugin id), with an argument schema taken from the plugin's own `en`.
  Same untrusted FTL subset and limits as language packs. The scope never
  falls back into app messages and can never override them.
- Elements store ids and args, so a language switch re-renders without losing
  focus or state.
- Third-party translations: a language pack may carry
  `plugins/<publisher>.<plugin>/*.ftl` (explicit bounded walk of that one
  subfolder level). Lookup per language in the chain: chosen source, then the
  other source, then the next language — a German pack translation is never
  shadowed by the author's English. A conflict is two different valid
  translations of the same id in the same language; a missing entry is just a
  supplement. Default source: author. Plugin settings show conflicts (ids,
  comments ignored) and a per-plugin, per-language source switch; removing a
  pack clears its choice and caches.

## Authoring tools

- Element registry → XSD (XML editors), reference, `llms.txt`.
  JSON Schema covers manifest, `data` fixtures and RPC.
- `arcanix check <dir>`: the same compiler as loading and preview. Checks
  every branch, component, reference, declaration, cycle, Fluent id and
  argument regardless of fixtures; dynamic data paths are checked against a
  declared data schema if present, otherwise reported as fixture
  observations. Output: stable code, severity, file, range, component path,
  message, suggestion (did-you-mean); `--json`; non-zero exit on errors.
- Preview (first deliverable of tooling): standalone, never runs plugin code,
  never performs actions or writes the profile; fixed clock; fixtures for
  empty, long, error and stale data; theme and language switch incl. en-XA
  (moved from test-only to a developer feature); overflow check for supported
  elements against their actual bounds, with a deliberately narrow negative
  example. Auto-reload later.

## Security summary

Untrusted inputs: templates, components, FTL, images, fixtures, data, tokens.
Data never becomes markup or paths; whole-render budget; XML and package
limits; one package budget incl. decoded images; trusted frame; no
look-alike styles; gestures grant one effect; action allow-list and
revision checks; secrets outside templates; windows only from gestures, one
instance per name, global caps.

## Reference (acceptance)

The «Лимиты агентов» popup rebuilt as a plugin package: `popup.xml`,
components, ru/en FTL, fixtures, manifest settings for display mode.
Compared area: the panel without the scene background, the trusted header
replacing the demo header, Apply/Reset belonging to the settings page.
Fixed clock, data, font, size, language and both built-in themes; allowed
pixel difference set by the builder. Separately tested: selection change,
sort, language switch, data refresh, focus traversal. `arcanix check` clean;
the window opens from fixtures without plugin code.

## Order of work

1. Amend Shell and DS; one complete valid package written out (manifest, XML,
   FTL, fixture, actions) plus failing examples. Spikes: native popup
   anchoring on Windows and the Wayland fallback; reordering two keyed rows in
   iced.
2. Loader, registry, compiler, `check`, standalone preview over the renderer
   (column/row, card, list/scroll, text, icon, progress/meter, time, detail,
   button, segments, slider, if/for, selection, sort). Both themes, ru/en.
3. Integration: daemon multi-window, focus scoping, trusted frame, tray
   adapter, regular window, scheduler, snapshots, gesture effects. Measure
   cold/warm show, p95, CPU and total memory against Shell budgets on both
   renderers.
4. Forms (settings layout, secure input, drafts, fallback), plugin variants,
   third-party translations, grid/tabs.

## Left to the builder

Exact numeric limits and pixel tolerance; caching of compiled templates;
XSD generation details; preview command shape; timer source choice.
