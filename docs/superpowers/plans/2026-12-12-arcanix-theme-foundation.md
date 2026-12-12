# Arcanix: основа темы — план реализации

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Тип `ArcanixTheme`, файл темы по умолчанию с настройками и новая программа-витрина `arcanix-gallery` со всеми элементами, состояниями и примерами экранов, которая меняет тему на лету — без единого цвета, шрифта или стилевого замыкания мимо темы.

**Architecture:** Тема — JSON (`src/theme/default.json`), который разбирается в `ThemeFile`, проверяется и вместе со значениями настроек разрешается в плоскую структуру `Tokens`. `ArcanixTheme` хранит `Tokens`, реализует `iced::theme::Base` и `Catalog` каждого используемого виджета через перечисления классов; размеры, шрифты и иконки отдаёт через методы-помощники (`text`, `icon`), потому что `Catalog` iced управляет только цветами. Интерактивные элементы — собственные виджеты (`theme::widget`) с плавной сменой состояний, обводкой фокуса и обходом по Tab; кривые `cubic-bezier` считаются своим кодом. Код темы — библиотечная часть крейта; витрина — новый бинарник `src/bin/arcanix-gallery/`. До приёмки сохраняем старые демо для сравнения.

**Tech Stack:** Rust 2024, iced 0.14 (+ фичи `svg`, `advanced`), serde/serde_json, Medeo Sans v1.1.0, Lucide (lucide-static 1.91.0).

**Spec:** `docs/superpowers/specs/2026-12-12-arcanix-design-system-design.md` — этап 1 из «Порядка работ». Этапы 2–5 — отдельные планы.

## Global Constraints

- Корень крейта — `iced-demo/`. Команды Cargo запускать оттуда, пути `docs/` и команды Git указаны от корня worktree.
- iced 0.14, добавить фичи `svg` и `advanced`. Сохранить `advanced-shaping`. Без новых прямых зависимостей.
- Шрифт: Medeo Sans v1.1.0, статические `MedeoSans-Light.ttf` (300) и `MedeoSans-Medium.ttf` (500) из `fonts/MedeoSans/ttf/` репозитория `DNFDEVS/medeo-font`, рядом `OFL.txt`. Вариативный файл не используем.
- Иконки: Lucide (`lucide-static@1.91.0`, лицензия ISC, рядом `LICENSE`), только используемые SVG.
- Значения темы по умолчанию — ровно из раздела «Тема по умолчанию» спецификации. Прозрачность в hex округляется до 1/255; тесты сравнивают с допуском 0.003.
- В библиотеке и витрине вне `src/theme/` запрещены (старые демо `src/main.rs` и `src/bin/orbit-glass.rs` исключены): `Color::from_rgb*`, `Color::BLACK/WHITE`, `Font::with_name`, `.style(|…`, `.style(button::…)`, `Theme::Dark/Light`.
- Жёсткий предел всей релизной конфигурации — 150 МБ (150 000 000 байт). Методика в Task 12. Шрифты регистрировать один раз, неизменные данные темы и ассеты разделять через `Arc` при клонировании темы.
- Перед первым тестом нового модуля подключить его и `#[cfg(test)] mod tests` к дереву крейта. На красном шаге подтвердить ожидаемую причину ошибки. На зелёном сверить имена тестов через `cargo test --lib <фильтр> -- --list` для библиотеки или аналогичный запуск с `--bin`/`--test` для других целей и выполнить их. `running 0 tests` для целевого набора означает провал проверки.
- Сообщения коммитов заканчиваются строкой `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.

## Review Focus

1. Свой акцент очень светлый (`#FFFFFF`) или очень тёмный (`#000000`, `#1E3A8A`): текст на акценте должен остаться читаемым (≥ 4.5:1). Тест — Task 3.
2. Сохранённое значение настройки вне диапазона или неизвестного варианта (`roundness: "huge"`, `motion.speed: 10`): тема применяет значение по умолчанию этой настройки и не падает. Тест — Task 2.
3. Вариант `enum` ссылается в `tokens` на несуществующее значение темы, или `ref` образует цикл: тема отклоняется при загрузке с понятной ошибкой. Тест — Task 2.
4. Нет DWM (не Windows или `Applied(false)`): фон — `window.solid` с затемнением, слайдер видимости скрыт. Тест — Task 8.
5. Скорость анимаций на краях (0.5×, 3×) и системное «уменьшить движение»: длительности считаются верно, сдвиги и масштаб отключаются, анимируется только прозрачность. Тест — Task 6.
6. Тема, у которой красный уровень или основной текст плохо читаются на сплошном фоне: диалог предупреждения всё равно рисуется читаемо — цветами темы по умолчанию. Тест — Task 4.
7. Фокус: Tab доходит до каждой кнопки, переключателя, тумблера, чекбокса и слайдера в видимой секции и панели; обводка видна только после Tab, а не после клика. Тест — Tasks 7b–7c и 12.

## Not in this plan

- Перевод старых демо на тему. После приёмки их можно удалить по Task 13.
- Форма настроек, построенная из `fields` (этап 2). Здесь панель «Оформление» собрана вручную.

---

### Task 0: Проверка уже перенесённого крейта

**Files:**
- Existing: `iced-demo/` (локальный `target/` игнорируется).

- [x] **Step 1:** Копия уже в worktree, `fn backdrop(&self) -> Color` и независимые уровни материалов проверены. Не копировать повторно.
- [x] **Step 2:** `cargo test --locked --offline` — Expected: PASS, все существующие тесты (`hit_test`, `round_trip_and_conflict`, `repaint_only_on_sector_change`, `bad_data`, `independent_material_levels`, `wheel_hit_regions`).
- [ ] **Step 3:** Commit: `git add iced-demo && git commit -m "chore: import iced demos as baseline for Arcanix theme"`

### Task 1: Библиотечная часть крейта

**Files:**
- Create: `src/lib.rs`, `src/theme/mod.rs`
- Modify: `Cargo.toml` (фичи `svg`, `advanced` в `iced.features`)

**Interfaces:**
- Produces: крейт-библиотека `orbit_settings` с `pub mod theme;`. Бинарники импортируют `orbit_settings::theme::*`.

- [ ] **Step 1:** Создать `src/lib.rs` с `pub mod theme;` и пустой `src/theme/mod.rs`; добавить `"svg", "advanced"` в список фич iced.
- [ ] **Step 2:** `cargo build --bins && cargo test` — Expected: сборка и все тесты PASS. Отдельно выполнить `cargo check --all-targets --no-default-features --features software`. Включить обновлённый `Cargo.lock` в коммит.
- [ ] **Step 3:** Commit: `feat(theme): add library target for shared theme module`

### Task 2: Формат темы и разрешение значений

**Files:**
- Create: `src/theme/file.rs`, `src/theme/tokens.rs`, `src/theme/default.json`
- Modify: `src/theme/mod.rs` — добавить `mod file; mod tokens;` до первого запуска тестов и реэкспортировать публичный API задачи.
- Test: модуль `#[cfg(test)]` в `src/theme/file.rs`

**Interfaces:**
- Produces:
  - `pub struct ThemeFile { format_version: u32, id: String, name: String, settings_version: u32, fields: Vec<Field>, tokens: BTreeMap<String, TokenValue> }` (приватные поля, геттеры `id()`, `fields()`, `tokens()`). Десериализовать во внутренний `RawThemeFile` с `camelCase`, создавать `ThemeFile` только после проверки.
  - `pub struct Field { key, label, #[serde(flatten)] kind: FieldKind, default: Value, portable: bool }`; `FieldKind = Integer{min,max} | Number{min,max,step} | Boolean | Color{presets: Vec<Preset>} | Enum{options: Vec<EnumOption>}`, `EnumOption { value: String, label: String, tokens: BTreeMap<String, Value> }`, `Preset { value: String, label: String }`. JSON-тег типа — поле `"type"`.
  - `pub enum TokenValue { Ref { r#ref: String, alpha: f32 }, Setting { setting: String }, Literal(Value) }`. Реализовать строгий `Deserialize` по форме объекта. Объекты принимаются только с точным набором ключей `ref, alpha` или `setting`. Литералы — только строки, числа и bool. Вложенные роли хранить под плоскими ключами (`motion.fast.ms`, `motion.fast.curve`).
  - `pub type ThemeSettings = BTreeMap<String, Value>;`
  - `pub fn parse(json: &str) -> Result<ThemeFile, ThemeError>` — разбор + проверка ссылок.
  - `pub fn resolve(file: &ThemeFile, values: &ThemeSettings) -> Tokens` — недопустимое значение настройки заменяется её `default`.
  - `pub enum Material { Acrylic, Mica, Solid }`, `pub enum Level { Ok, Warn, Critical, Neutral }`; `Tokens` и вложенные структуры — `Clone, Debug, PartialEq`.
  - `pub enum ThemeError { Json(String), UnknownRef(String), Cycle(String), UnknownSetting(String), UnknownToken { option: String, token: String }, WrongType(String), Invalid { path: String, reason: String } }`.
  - `Tokens` в `tokens.rs`: вложенные структуры `colors`, `radius { window, control, button }`, `space { pad, gap, row_pad }`, `size { row, bar, track, handle }`, `font { family, display, title, strong, body, caption: TextStyle { size: f32, weight: u16 } }`, `icon { stroke: f32 }`, `menu { sector, sector_hover, sector_pressed, sector_selected, hub: Color, pop, inner, corner: f32 }`, `motion { fast, base, enter, exit: MotionToken { ms: u32, curve: String }, enter_scale: f32, enter_shift: f32, speed: f32 }`, `material { kind: Material, visibility_acrylic: u8, visibility_mica: u8, darkening: u8 }`, `glow { blur, hover_blur: f32 }`, `accent_presets: Vec<(String, Color)>`. Поля `colors` — по таблице «Цвета» спецификации плюс `glow_hover`, `window_shadow`, `window_highlight`.
  - Дополнить `Tokens` группами `controls` (segment_track (белый 0.06), тумблер, чекбокс, ручки, дорожки слайдера и прогресса, цвета состояний), `interaction` (осветление, затемнение, прозрачность disabled, масштаб нажатия, обводки и отступ фокуса), `layout` (отступ карточки, тень окна, размеры иконок, образцов и аватара), `menu.radius`, `menu.gap_deg`, `menu.hub_line`. Все численные параметры оформления Tasks 4–11 ниже задают значения `default.json`. Каждый использовать через токен, включая 12 для отступа карточки. В коде остаются размеры демонстрационного окна и тестовых областей, данные примеров и постоянные инварианты предупреждения.

Формат `default.json`: настройки `accent` (color, presets — пять цветов спецификации, default `#8FCDFF`), `material` (enum `acrylic|mica|solid`), `visibility.acrylic` (integer 0–100, default 37), `visibility.mica` (integer 0–100, default 27), `darkening` (integer 0–95, default 0), `roundness` (enum из примера спецификации, default `soft`), `motion.speed` (number 0.5–3, step 0.1, default 1). Цвета — `"#RRGGBB"` или `"#RRGGBBAA"`. Настройка акцента принимает только непрозрачный RGB. Нормализовать значения полей до сохранения в теме, чтобы `value` совпадал с отображаемым результатом.

1. В `parse` проверить версию, уникальность ключей до сборки карт, обязательные роли, типы, допустимые диапазоны, конечность чисел, границы и шаг полей, defaults, presets, уникальность вариантов и совместимость каждой ссылки на настройку. Для каждого варианта разрешить только типизированные литералы существующих ролей. Отклонить конфликт переопределений разных полей, включая неактивные варианты. Проверить исходный граф цветов DFS, включая скрытые варианты перекрываемых ролей. Для alpha допустимы 0..=1.
2. Разрешать только проверенный файл. Для тестовых изменений править JSON до `parse`. Некорректное сохранённое значение заменить default своего поля, неизвестное пропустить. Сначала наложить выбранные наборы enum на исходные определения, затем разрешить setting и цепочки ref с мемоизацией, после этого вычислить производные роли и собрать Tokens. При ошибке загрузки сохранить предыдущую тему.

- [ ] **Step 1: Write failing tests**

```rust
#[test] fn default_theme_matches_spec() {
    let t = resolve(&parse(DEFAULT_JSON).unwrap(), &ThemeSettings::new());
    assert_eq!((t.radius.window, t.radius.control, t.radius.button), (22., 14., 20.));
    assert_eq!(t.colors.accent, hex("#8FCDFF"));
    assert_close(t.colors.selection, with_alpha(hex("#8FCDFF"), 0.17));
    assert_close(t.colors.surface_card, with_alpha(WHITE, 0.045));
    assert_eq!(t.colors.level_critical, hex("#F2545B"));
    assert_eq!((t.font.body.size, t.font.body.weight, t.font.strong.weight), (14., 300, 500));
    assert_eq!((t.motion.base.ms, t.motion.base.curve.as_str()), (180, "emphasized"));
    assert_eq!(t.material.visibility_acrylic, 37);
}
#[test] fn enum_option_bundle_overrides() {
    let t = resolve(&file(), &settings(&[("roundness", json!("sharp"))]));
    assert_eq!((t.radius.window, t.radius.control, t.radius.button), (12., 6., 6.));
}
#[test] fn custom_accent_drives_selection() {
    let t = resolve(&file(), &settings(&[("accent", json!("#FF0000"))]));
    assert_close(t.colors.selection, Color::from_rgba(1., 0., 0., 0.17));
}
#[test] fn invalid_values_fall_back_to_defaults() {
    let t = resolve(&file(), &settings(&[("roundness", json!("huge")), ("motion.speed", json!(10)), ("accent", json!("blue"))]));
    assert_eq!(t.radius.window, 22.); assert_eq!(t.motion.speed, 1.); assert_eq!(t.colors.accent, hex("#8FCDFF"));
}
#[test] fn rejects_cycle_unknown_ref_and_unknown_option_token() {
    assert!(matches!(parse(&patched(r#""a":{"ref":"b","alpha":1},"b":{"ref":"a","alpha":1}"#)), Err(ThemeError::Cycle(_))));
    assert!(matches!(parse(&patched(r#""x":{"ref":"nope","alpha":1}"#)), Err(ThemeError::UnknownRef(_))));
    assert!(matches!(parse(&with_option_token("radius.nope")), Err(ThemeError::UnknownToken { .. })));
}
```

- [ ] Добавить `enum_override_propagates_to_references` (вариант задаёт красный accent, проверять selection и glow), `rejects_conflicting_bundles`, `rejects_missing_required_token`, `rejects_duplicate_keys` на сырой строке, `rejects_bad_default_and_inactive_option`, `rejects_ambiguous_object`, `rejects_unknown_setting`, `rejects_wrong_ref_type` и `rejects_bad_alpha`. Для чисел проверить шаг 0.1 с допуском 1e-5 и ошибку на 0.55.

`hex`, `with_alpha`, `assert_close` (допуск 0.003 на канал), `file()`, `settings()`, `patched()` (вставляет пары в `tokens` копии default.json), `with_option_token()` — тестовые помощники в том же модуле. `DEFAULT_JSON = include_str!("default.json")`.

- [ ] **Step 2:** `cargo test --lib theme::file` — Expected: FAIL (функции не определены).
- [ ] **Step 3:** Реализовать `parse`, `resolve`, `Tokens` и написать `default.json` по спецификации. Цикл ищется обходом в глубину по `ref`.
- [ ] **Step 4:** `cargo test --lib theme::file` — Expected: PASS.
- [ ] **Step 5:** Commit: `feat(theme): theme file format, validation and token resolution`

### Task 3: Цвет — контраст, текст на акценте, подложка окна

**Files:**
- Create: `src/theme/color.rs` (+ тесты в нём)
- Modify: `src/theme/mod.rs` — добавить `mod color;` до первого запуска тестов и реэкспортировать публичный API задачи.

**Interfaces:**
- Consumes: `Tokens` (Task 2).
- Produces:
  - `pub fn contrast(a: Color, b: Color) -> f32` — коэффициент WCAG 2.x.
  - `pub fn on_accent(accent: Color, dark: Color, light: Color) -> Color` — из двух вариантов тот, у которого контраст с акцентом выше. При максимуме ниже 4.5 выбрать лучшую из пары BLACK/WHITE. Сравнивать с фактическим фоном состояния, полупрозрачные кандидаты предварительно скомпоновать с ним.
  - `pub fn lighten(c: Color, k: f32) -> Color`, `pub fn darken(c: Color, k: f32) -> Color` — смешивание с белым/чёрным в доле `k`.
  - `pub fn backdrop(t: &Tokens, dwm_ok: bool) -> Color` — фон окна. При `dwm_ok && kind != Solid`: цвет `window_veil`, альфа `1 - v·(1 - d)`, где `v` — видимость текущего материала / 100, `d` — затемнение / 100. Иначе — `window_solid`, каналы × `(1 - d)`, альфа 1. Возвращать обычный RGBA. Преобразование в формат поверхности выполняет только композитор (Task 8).
- Тестовый помощник `default_tokens()` = `resolve(&parse(DEFAULT_JSON).unwrap(), &ThemeSettings::new())`.
- `resolve` (Task 2) вызывает `on_accent(accent, #0D1118, text_primary)` для `colors.text_on_accent`.

- [ ] **Step 1: Write failing tests**

```rust
#[test] fn wcag_extremes() { assert!((contrast(Color::WHITE, Color::BLACK) - 21.).abs() < 0.01); }
#[test] fn on_accent_keeps_contrast() {
    for a in ["#8FCDFF", "#FFFFFF", "#000000", "#1E3A8A", "#777777"] {
        let c = on_accent(hex(a), hex("#0D1118"), hex("#EEF1F7"));
        assert!(contrast(c, hex(a)) >= 4.5, "{a}");
    }
    assert_eq!(on_accent(hex("#8FCDFF"), hex("#0D1118"), hex("#EEF1F7")), hex("#0D1118"));
    assert_eq!(on_accent(hex("#1E3A8A"), hex("#0D1118"), hex("#EEF1F7")), hex("#EEF1F7"));
}
#[test] fn mid_gray_uses_black() { assert_eq!(on_accent(hex("#777777"), hex("#0D1118"), hex("#EEF1F7")), Color::BLACK); }
#[test] fn backdrop_levels() {
    let mut t = default_tokens();
    assert!((backdrop(&t, true).a - 0.63).abs() < 0.001);
    t.material.kind = Material::Mica; assert!((backdrop(&t, true).a - 0.73).abs() < 0.001);
    t.material.kind = Material::Acrylic; t.material.visibility_acrylic = 100; assert_eq!(backdrop(&t, true).a, 0.);
    t.material.darkening = 50; assert!((backdrop(&t, true).a - 0.5).abs() < 0.001);
    assert_eq!(backdrop(&t, false).a, 1.);
}
```

- [ ] **Step 2:** `cargo test --lib theme::color` — Expected: FAIL.
- [ ] **Step 3:** Реализовать функции и подключить `on_accent` в `resolve`.
- [ ] **Step 4:** `cargo test --lib theme` — Expected: PASS (включая тесты Task 2).
- [ ] **Step 5:** Commit: `feat(theme): contrast, on-accent text and window backdrop`

### Task 4: `ArcanixTheme` и каталоги виджетов

**Files:**
- Modify: `src/theme/mod.rs`
- Create: `src/theme/catalog.rs` (+ тесты в нём)

**Interfaces:**
- Consumes: `parse`, `resolve`, `ThemeSettings`, `Tokens`, `backdrop`, `lighten`, `darken`.
- Produces:
  - `pub struct ArcanixTheme { file: Arc<ThemeFile>, values: ThemeSettings, tokens: Arc<Tokens>, dwm_ok: bool, name: String, revision: u64, reduced: bool }`.
  - `impl Default for ArcanixTheme` — встроенный `default.json` и значения по умолчанию; `ArcanixTheme::from_file(file: ThemeFile, values: ThemeSettings) -> Result<Self, ThemeError>`; `pub fn file(&self) -> &ThemeFile`. Встроенные данные хранить в OnceLock<Arc<BuiltinData>>. Инициализировать напрямую из JSON без вызова Default изнутри кеша. В Task 5 добавить туда IconSet. Повторные вызовы Default, Base::default и откат диалога разделяют неизменяемые данные, сохраняя независимые настройки экземпляров.
  - `pub fn tokens(&self) -> &Tokens`, `pub fn set(&mut self, key: &str, value: Value) -> Result<(), ThemeError>` (неизвестный ключ — `UnknownSetting`; иначе нормализация и пересчёт `tokens`, `revision += 1`, `name = format!("{}#{}", file.id, revision)`), `pub fn value(&self, key: &str) -> &Value`, `pub fn set_dwm_ok(&mut self, ok: bool)` (тоже увеличивает `revision`).
  - `impl iced::theme::Base`: `default(_) -> <Self as Default>::default()`, `mode -> Mode::Dark`, `base -> Style { background_color: backdrop(..), text_color: text_primary }`, `palette -> None`, `name -> &self.name`.
  - Классы и каталоги: `button::Catalog` с `pub enum ButtonClass { Primary, Secondary, Ghost, Row { selected: bool }, Segment { selected: bool }, Swatch { color: Color, selected: bool }, TitleBar }`; `container::Catalog` с `pub enum ContainerClass { Plain, Card, Panel, Tile(ColorRole), Avatar, Dialog, Scrim }`; `text::Catalog` с `pub enum TextClass { Inherit, Primary, Secondary, Accent, OnAccent, Level(Level) }`; `svg::Catalog` с `pub enum SvgClass { Primary, Secondary, Accent, OnAccent, Danger }`; `progress_bar::Catalog` с `pub enum ProgressClass { Accent, Level(Level) }` (дорожка белый 0.10, высота `size.bar`, радиус 999); `slider`, `checkbox`, `toggler`, `text_input`, `scrollable` — `Class<'a> = ()`.
  - `ColorRole` перечисляет цветовые роли для плиток. `Row` использует прозрачный фон, `surface.row-hover`, `selection.pressed`, `selection` соответственно в покое, при наведении, нажатии и выборе. Нажатие приоритетнее выбора. `Avatar` использует surface.control, `Scrim` — window.shadow, `Dialog` — сплошную поверхность, `Danger` — level.critical. Не реализовывать From<StyleFn>.
  - `ArcanixTheme::dialog_style(&self) -> DialogStyle` возвращает общую для всего поддерева проверенную тему (`theme: ArcanixTheme`, дешёвый клон), `warning_size: f32` и `fallback: bool`. Проверять непрозрачный window.solid, контраст с ним для level.critical, text.primary и знака ≥4.5 с учётом альфы, размеры Title ≥17, Body и Strong ≥14, видимый встроенный Warning ≥32 с положительной толщиной линии. При любом провале брать **всю** встроенную тему со штатными настройками для диалога, включая шрифты, иконку, чекбокс и кнопки. Не менять глобальную тему.

Правила стилей — таблица «Состояния» спецификации: `Primary` — фон `accent`, текст `text_on_accent`, тень `colors.glow`/`glow.blur`; наведение — `lighten(accent, 0.12)`, тень `glow_hover`/`glow.hover_blur`; нажатие — `darken(accent, 0.18)`, без тени; неактивна — альфа 0.38 у фона и текста, без тени. `Secondary` — `surface_control`, обводка `line` 1; наведение `surface_control_hover`; нажатие белый 0.04. `Ghost` — без фона; наведение `surface_control`; нажатие белый 0.03. Для каждого включённого состояния с акцентным фоном пересчитать текст и иконку через `on_accent` по итоговому цвету, включая промежуточные кадры. Контент кнопки должен наследовать цвет от кнопки через `TextClass::Inherit`. Радиус у `Primary/Secondary/Ghost/Segment` — `radius.button`. `Segment{selected}` — выбранный как `Primary` без свечения, невыбранный — без фона, текст `text_secondary`. `Swatch` — круг (радиус 999) цвета `color`, выбранный — обводка `text_primary` 2. `Card` — `surface_card`, обводка `line`, радиус `radius.control`. `Panel` — `surface_card`, обводка `line`, радиус `radius.window`, тень `window_shadow` (y 18, blur 44). Слайдер — дорожка `size.track` (`accent` / белый 0.14), круглая ручка `size.handle` белая.

- [ ] **Step 1: Write failing tests**

```rust
#[test] fn primary_button_states() {
    let t = <ArcanixTheme as Default>::default(); let k = t.tokens().colors.clone();
    let s = |st| button::Catalog::style(&t, &ButtonClass::Primary, st);
    assert_eq!(s(button::Status::Active).background, Some(k.accent.into()));
    assert_eq!(s(button::Status::Active).text_color, k.text_on_accent);
    assert_eq!(s(button::Status::Hovered).background, Some(lighten(k.accent, 0.12).into()));
    assert_eq!(s(button::Status::Pressed).shadow.blur_radius, 0.);
    assert!((s(button::Status::Disabled).text_color.a - 0.38).abs() < 0.001);
}
#[test] fn roundness_reaches_widgets() {
    let mut t = <ArcanixTheme as Default>::default(); t.set("roundness", json!("round")).unwrap();
    assert_eq!(button::Catalog::style(&t, &ButtonClass::Secondary, button::Status::Active).border.radius, 999.0.into());
    assert_eq!(container::Catalog::style(&t, &ContainerClass::Panel).border.radius, 28.0.into());
}
#[test] fn dialog_falls_back_when_unreadable() {
    let mut raw: Value = serde_json::from_str(DEFAULT_JSON).unwrap();
    raw["tokens"]["level.critical"] = json!("#2A1E22");
    let file = parse(&raw.to_string()).unwrap();
    let t = ArcanixTheme::from_file(file, ThemeSettings::new()).unwrap();
    let d = t.dialog_style();
    assert!(d.fallback);
    assert_eq!(d.theme.tokens(), <ArcanixTheme as Default>::default().tokens());
}

#[test] fn name_changes_on_every_change() {
    let mut t = <ArcanixTheme as Default>::default(); let a = t.name().to_owned();
    t.set("accent", json!("#BDB1FF")).unwrap(); assert_ne!(t.name(), a);
    let b = t.name().to_owned(); t.set_dwm_ok(true); assert_ne!(t.name(), b);
    assert!(matches!(t.set("nope", json!(1)), Err(ThemeError::UnknownSetting(_))));
}
```

- [ ] Проверить `dialog_style` на мелком шрифте, прозрачном фоне, невидимом знаке, прозрачном красном, плохом контрасте основного текста и корректной пользовательской теме без отката. Для `Primary` и выбранного `Segment` перебрать 256 серых акцентов в Active/Hovered/Pressed и проверять контраст ≥4.5. Отдельно проверить четыре фона `Row`.
- [ ] **Step 2:** `cargo test --lib theme::catalog` — Expected: FAIL.
- [ ] **Step 3:** Реализовать `ArcanixTheme`, `Base` и каталоги.
- [ ] **Step 4:** `cargo test --lib theme` — Expected: PASS.
- [ ] **Step 5:** Commit: `feat(theme): ArcanixTheme with iced Base and widget catalogs`

### Task 5: Шрифт и иконки

**Files:**
- Create: `assets/fonts/MedeoSans-Light.ttf`, `assets/fonts/MedeoSans-Medium.ttf`, `assets/fonts/OFL.txt`, `assets/lucide/*.svg` (`timer`, `cloud`, `music`, `folder`, `sliders-horizontal`, `power`, `search`, `calendar`, `check`, `minus`, `x`, `refresh-cw`, `chevron-right`, `palette`, `toggle-left`, `circle-dot`, `app-window`, `play`, `triangle-alert`), `assets/lucide/LICENSE`, `src/theme/assets.rs` (+ тесты)
- Modify: `src/theme/mod.rs`

**Interfaces:**
- Consumes: `ArcanixTheme`, `Tokens.font`, `Tokens.icon.stroke`, `TextClass`, `SvgClass`.
- Produces:
  - `pub const FONTS: [&[u8]; 2]` — байты обоих TTF (`include_bytes!`), передаются в `application(..).font(..)`.
  - `pub enum TextRole { Display, Title, Strong, Body, Caption, Value }`; `ArcanixTheme::font(&self, role: TextRole) -> (Font, f32)` — семейство `font.family`, вес 300 → `Weight::Light`, 400 → `Normal`, 500 → `Medium`, 600 → `Semibold`. `Value` = `Strong`.
  - `ArcanixTheme::text<'a>(&self, role: TextRole, content: impl text::IntoFragment<'a>) -> Text<'a, ArcanixTheme>` — размер, шрифт, класс (`Caption` → `TextClass::Secondary`, иначе `Primary`); `Value` дополнительно `.wrapping(Wrapping::None)`.
  - `pub enum Icon { Timer, Cloud, Music, Folder, Settings, Power, Search, Calendar, Check, Minimize, Close, Refresh, ChevronRight, Palette, Controls, Menu, Window, Play, Warning }`.
  - `ArcanixTheme::icon_handle(&self, icon: Icon) -> svg::Handle` — SVG с заменой `stroke-width="2"` на `stroke-width="{icon.stroke}"`. Хранить один `Arc<IconSet>` в теме с ключом из идентификатора набора и `stroke.to_bits()`. Перестраивать только при изменении ключа, без накопления старых наборов. Для fallback использовать общий встроенный набор.
  - `ArcanixTheme::icon(&self, icon: Icon, size: f32, class: SvgClass) -> Svg<'static, ArcanixTheme>`. Для содержимого акцентной кнопки в Task 7b использовать отдельный `InheritedIcon` из `src/theme/widget/inherited_icon.rs`. В draw брать цвет из renderer::Style.text_color. Для всех SVG, включая Canvas, передавать в фильтр только RGB с альфой 1, а в opacity самого SVG — альфу цвета, умноженную на текущую прозрачность перехода ровно один раз. Вспомогательный метод icon применяет Svg::opacity для цвета своего класса. Сохранять тот же handle. Штатный `Svg` получает цвет из собственного каталога и для наследования цвета кадра не подходит.

- [ ] **Step 1:** Скачать ассеты: шрифты и `OFL.txt` из релиза `v1.1.0` `DNFDEVS/medeo-font`; SVG и `LICENSE` с `https://unpkg.com/lucide-static@1.91.0/icons/<name>.svg` и `…/LICENSE`. Сохранить в отдельный пустой каталог, проверить, что SVG — обычная разметка без `<script>`, затем перенести в `assets/`.
- [ ] **Step 2: Write failing tests**

```rust
#[test] fn text_roles_follow_tokens() {
    let t = <ArcanixTheme as Default>::default();
    assert_eq!(t.font(TextRole::Body), (Font { weight: Weight::Light, ..Font::with_name("Medeo Sans") }, 14.));
    assert_eq!(t.font(TextRole::Display).1, 28.);
    assert_eq!(t.font(TextRole::Strong).0.weight, Weight::Medium);
    assert_eq!(t.font(TextRole::Caption).1, 12.5);
}
#[test] fn every_icon_uses_theme_stroke() {
    for icon in Icon::ALL { let svg = icon_source(icon, 1.6);
        assert!(svg.contains(r#"stroke-width="1.6""#) && !svg.contains(r#"stroke-width="2""#), "{icon:?}"); }
}
#[test] fn fonts_are_embedded() { assert!(FONTS.iter().all(|f| f.starts_with(&[0, 1, 0, 0]))); }
```

`Icon::ALL: [Icon; 19]` и `fn icon_source(icon: Icon, stroke: f32) -> String` — часть `assets.rs`.

- [ ] Проверить `Arc::ptr_eq` после клонирования, 100 смен акцента, скорости и видимости. При смене stroke должен появиться другой набор с новой толщиной.
- [ ] **Step 3:** `cargo test --lib theme::assets` — Expected: FAIL.
- [ ] **Step 4:** Реализовать.
- [ ] **Step 5:** `cargo test --lib theme` — Expected: PASS.
- [ ] **Step 6:** Commit: `feat(theme): embed Medeo Sans and Lucide icons, text roles`

### Task 6: Анимации и кривые

**Files:**
- Create: `src/theme/motion.rs` (+ тесты)
- Modify: `src/theme/mod.rs` — добавить `mod motion;` до первого запуска тестов и реэкспортировать публичный API задачи.
- Modify: `src/theme/file.rs` (проверка кривых)

**Interfaces:**
- Consumes: `Tokens.motion`.
- Produces:
  - `pub struct Curve { x1: f32, y1: f32, x2: f32, y2: f32 }`; `Curve::parse(s: &str) -> Option<Curve>` — `cubic-bezier(x1, y1, x2, y2)` (x1, x2 в 0..=1) или имя: `linear` (0,0,1,1), `ease` (.25,.1,.25,1), `ease-in` (.42,0,1,1), `ease-out` (0,0,.58,1), `ease-in-out` (.42,0,.58,1), `emphasized` (.2,.8,.2,1); `Curve::at(&self, x: f32) -> f32` — x зажат в 0..=1, t находится бисекцией по x(t) (30 итераций), возвращается y(t). Этот же шаг добавляет в `theme::file::parse` (Task 2) проверку значений `motion.*.curve`: неразборчивая кривая — `ThemeError::WrongType`; тест `rejects_bad_curve` в `file.rs`.
  - `pub struct Tween { from: f32, to: f32, start: Instant, duration: Duration, curve: Curve }`: `Tween::settled(v: f32) -> Tween`, `value(&self, now: Instant) -> f32`, `is_running(&self, now) -> bool`, `retarget(&mut self, to: f32, now: Instant, duration: Duration, curve: Curve)` — новая анимация стартует от текущего `value(now)`, без скачка; `duration == 0` — сразу `to`.
  - `pub enum MotionKind { Fast, Base, Enter, Exit }`.
  - `pub struct Motion { tokens: MotionTokens, reduced: bool }`, `Motion::new(tokens: MotionTokens, reduced: bool) -> Motion`; `ArcanixTheme::motion(&self) -> Motion`.
  - `Motion::duration(&self, kind) -> Duration` = `ms / speed` (скорость зажата в 0.5..=3, целые миллисекунды вниз). При reduced сохранять длительность только для прозрачности. `Motion::duration_for(kind, channel)` с `Channel::{Opacity, Color, Transform}` возвращает ноль для остальных каналов при reduced. Использовать во всех переходах.
  - `Motion::curve(&self, kind) -> Curve`, `Motion::allows_transform(&self) -> bool` = `!reduced` — сдвиги и масштаб.
  - `pub fn system_reduced_motion() -> bool` — Windows вызывает `SystemParametersInfoW(0x1042, 0, &mut enabled, 0)` с `BOOL` (i32). Возврат сообщает успех, `pvParam` содержит настройку. `fn reduced_from_spi(ok: bool, enabled: i32) -> bool { ok && enabled == 0 }`. При ошибке Windows использовать false. На Fedora читать настройку текущего сеанса по правилам ниже. Кешировать результат первого системного запроса на процесс в OnceLock<bool> до запуска iced, включая ошибку. Все конструкторы читают тот же кеш, значение сохранять при `set`. Для тестов внедрять флаг явно.
  - Fedora — добавить `src/theme/motion/linux.rs` под `cfg(target_os = "linux")`. Для GNOME читать `gsettings get org.gnome.desktop.interface enable-animations`, для Plasma — `kreadconfig6 --file kdeglobals --group KDE --key AnimationDurationFactor`, для Hyprland — `hyprctl getoption animations:enabled -j`. Выбирать адаптер по `XDG_CURRENT_DESKTOP` с учётом регистра и списка через `:`. Отключению соответствуют `false`, нулевой множитель и JSON `int == 0`. Запускать через `Command` с фиксированными аргументами без shell, один раз при старте до первого показа, с тайм-аутом 1 с и завершением зависшего процесса. Учитывать дочерний процесс в замере памяти. При отсутствии инструмента, ошибке или неизвестном ответе вернуть `None`, записать диагностику и консервативно оставить только прозрачность. Не выдавать fallback за успешно прочитанную настройку.

- [ ] **Step 1: Write failing tests**

```rust
#[test] fn bezier_matches_reference() {
    let e = Curve::parse("emphasized").unwrap();
    for (x, y) in [(0.1, 0.3967), (0.25, 0.7673), (0.5, 0.9461), (0.75, 0.9911)] { assert!((e.at(x) - y).abs() < 0.002, "{x}"); }
    let i = Curve::parse("cubic-bezier(.42, 0, 1, 1)").unwrap();
    assert!((i.at(0.5) - 0.3154).abs() < 0.002);
    assert_eq!((e.at(0.), e.at(1.), e.at(-1.), e.at(2.)), (0., 1., 0., 1.));
    assert!(Curve::parse("cubic-bezier(2, 0, 1, 1)").is_none() && Curve::parse("bouncy").is_none());
}
#[test] fn tween_retargets_without_jump() {
    let t0 = Instant::now(); let c = Curve::parse("linear").unwrap();
    let mut tw = Tween::settled(0.); tw.retarget(1., t0, Duration::from_millis(100), c);
    let mid = tw.value(t0 + Duration::from_millis(50)); assert!((mid - 0.5).abs() < 0.01);
    tw.retarget(0., t0 + Duration::from_millis(50), Duration::from_millis(100), c);
    assert!((tw.value(t0 + Duration::from_millis(50)) - mid).abs() < 0.01);
    assert!(!tw.is_running(t0 + Duration::from_millis(200)));
}
#[test] fn speed_scales_durations() {
    let mut t = <ArcanixTheme as Default>::default();
    assert_eq!(t.motion().duration(MotionKind::Base), Duration::from_millis(180));
    t.set("motion.speed", json!(2.0)).unwrap(); assert_eq!(t.motion().duration(MotionKind::Base), Duration::from_millis(90));
    t.set("motion.speed", json!(0.5)).unwrap(); assert_eq!(t.motion().duration(MotionKind::Exit), Duration::from_millis(280));
    t.set("motion.speed", json!(3.0)).unwrap(); assert_eq!(t.motion().duration(MotionKind::Enter), Duration::from_millis(73));
}
#[test] fn reduced_motion_keeps_fades_only() {
    let m = Motion::new(<ArcanixTheme as Default>::default().tokens().motion.clone(), true);
    assert!(!m.allows_transform()); assert_eq!(m.duration(MotionKind::Fast), Duration::from_millis(120));
    assert_eq!(m.duration_for(MotionKind::Enter, Channel::Opacity), Duration::from_millis(220));
    for c in [Channel::Color, Channel::Transform] { assert_eq!(m.duration_for(MotionKind::Base, c), Duration::ZERO); }
}
#[test] fn spi_result_is_not_the_setting() { assert!(reduced_from_spi(true, 0)); assert!(!reduced_from_spi(true, 1)); assert!(!reduced_from_spi(false, 0)); }
```

- [ ] До реализации добавить тесты адаптеров с подменой запуска команды. Для каждого окружения проверить включение и отключение, ошибку процесса, тайм-аут и неверный формат. В CI на Linux проверить `cargo test --lib theme::motion`.
- [ ] **Step 2:** `cargo test --lib theme::motion` — Expected: FAIL.
- [ ] **Step 3:** Реализовать.
- [ ] **Step 4:** `cargo test --lib theme` — Expected: PASS.
- [ ] **Step 5:** Commit: `feat(theme): cubic-bezier curves, tweens, speed and reduced motion`

### Task 7a: Состояния и прерываемые переходы

**Files:**
- Create: `src/theme/widget/mod.rs`, `src/theme/widget/interaction.rs` (+ тесты). Подключить модуль в `src/theme/mod.rs`.

**Interfaces:**
- Consumes: `ArcanixTheme`, `button::Catalog`-стили (Task 4), `Motion`, `Tween`, `Curve` (Task 6), `Icon::Check`.
- Produces (всё `pub` в `orbit_settings::theme::widget`):
  - `enum Status { Active, Hovered, Pressed, Disabled }`; `struct Interaction { hovered: bool, pressed: bool, focused: bool, focus_visible: bool, cur: Status }` с методами `cursor(&mut self, inside: bool, now: Instant, m: &Motion)`, `press(&mut self, inside: bool, now, m) -> bool` (захват), `release(&mut self, inside: bool, now, m) -> bool` (клик), `key(&mut self, key: Named) -> bool` (Enter или Space при фокусе — активация), `focus(&mut self, by_keyboard: bool)`, `unfocus(&mut self)`, `disabled(&mut self, d: bool)`. `status(&self) -> Status` возвращает целевое состояние. Нажатие мышью снимает `focus_visible`. `StyleTransition` хранит два стиля и прогресс. `new(style)`, `sample(now) -> button::Style`, `retarget(style, now, motion)` при новой цели сохраняет текущий `sample(now)` как начало и запускает **новый** переход 0→1 за Fast. Повтор той же цели не перезапускает переход. Цвет и положение используют соответствующий канал. Для выбора использовать Base.
  - `fn lerp_style(a: &button::Style, b: &button::Style, t: f32) -> button::Style` — линейно цвета фона (нет фона = прозрачный), текста, обводки и тени, толщина обводки и размытие тени. Для включённых Primary и выбранного Segment сразу после `lerp_style` заменить интерполированный цвет текста результатом `on_accent` по полученному фону. Хранить кандидаты цвета в `StyleTransition` для этих классов. `sample` возвращает уже скорректированный стиль. При смене кандидата допустим мгновенный переход цвета текста ради контраста.

- [ ] **Step 1: Write failing tests**

```rust
// interaction.rs
#[test] fn hover_then_press() {
    let m = <ArcanixTheme as Default>::default().motion(); let t0 = Instant::now(); let mut i = Interaction::default();
    i.cursor(true, t0, &m);
    assert_eq!(i.status(), Status::Hovered);
    i.press(true, t0 + Duration::from_millis(40), &m); assert_eq!(i.status(), Status::Pressed);
}
#[test] fn click_requires_release_inside() {
    let m = <ArcanixTheme as Default>::default().motion(); let t = Instant::now(); let mut i = Interaction::default();
    assert!(i.press(true, t, &m)); assert!(!i.release(false, t, &m));
    assert!(i.press(true, t, &m)); assert!(i.release(true, t, &m));
}
#[test] fn focus_ring_only_from_keyboard() {
    let m = <ArcanixTheme as Default>::default().motion(); let t = Instant::now(); let mut i = Interaction::default();
    i.focus(true); assert!(i.focus_visible && i.key(Named::Enter) && i.key(Named::Space));
    i.press(true, t, &m); assert!(!i.focus_visible);
    i.unfocus(); assert!(!i.key(Named::Enter));
}
#[test] fn disabled_ignores_input() {
    let m = <ArcanixTheme as Default>::default().motion(); let t = Instant::now(); let mut i = Interaction::default();
    i.disabled(true); i.focus(true);
    assert!(!i.press(true, t, &m) && !i.key(Named::Enter)); assert_eq!(i.status(), Status::Disabled);
}
#[test] fn lerp_style_midpoint() {
    let t = <ArcanixTheme as Default>::default(); let k = &t.tokens().colors;
    let a = button::Catalog::style(&t, &ButtonClass::Secondary, button::Status::Active);
    let b = button::Catalog::style(&t, &ButtonClass::Secondary, button::Status::Hovered);
    let Some(Background::Color(c)) = lerp_style(&a, &b, 0.5).background else { panic!() };
    assert!((c.a - (k.surface_control.a + k.surface_control_hover.a) / 2.).abs() < 0.003);
}

```

- [ ] Для `StyleTransition` при reduced=false проверить точные концы в 0 и 120 мс, непрерывность до и после смены цели на 40 мс, быстрый выход и повторный вход, второй переход после завершения первого. Для reduced=true новый цвет виден сразу.
- [ ] `animated_accent_contrast` — для `#777777` проверить Active → Pressed → Hovered и прерывание на 40 мс у обоих акцентных классов. На 101 равномерной отметке каждого перехода контраст текста с фоном ≥4.5, включая середину. В точке прерывания проверить непрерывность фона.

- [ ] **Step 2:** `cargo test --lib theme::widget::interaction` — Expected: FAIL.
- [ ] Реализовать `Interaction`, `StyleTransition` и `lerp_style`.
- [ ] **Step 4:** `cargo test --lib theme` — Expected: PASS.
- [ ] Commit: `feat(theme): continuous interrupted transitions`

### Task 7b: Кнопка и обход фокуса

- Create: `src/theme/widget/button.rs`, тесты обхода в `src/theme/widget/mod.rs`.
  - `fn button<'a, M>(theme: &ArcanixTheme, content: impl Into<Element<'a, M, ArcanixTheme>>) -> Button<'a, M>` с `.on_press(M)`, `.on_press_maybe(Option<M>)`, `.class(ButtonClass)`, `.padding(..)`, `.width(..)`. Стиль кадра — `StyleTransition::sample(now)`; при `Pressed` и `allows_transform()` содержимое масштабируется к 0.97 (`renderer.with_transformation`). Обводка фокуса — при `focused && focus_visible`: прямоугольник шире границ на 4 (отступ 2 + толщина 2), радиус = радиус кнопки + 2, цвет `accent`, толщина 2, без заливки. Передать итоговый цвет кадра дочерним Text с Inherit и `InheritedIcon` через `renderer::Style`. В тесте отрисовки записать RGB фильтра и opacity SVG на промежуточных кадрах из `animated_accent_contrast` и сверить с цветом текста. Проверить disabled с opacity 0.38, при дополнительном затухании 0.5 ожидать 0.19. Сравнить фактические пиксели сплошной части иконки с эталонной заливкой той же прозрачности на обоих рендерах.
  - Каждый виджет: `Widget<M, ArcanixTheme, Renderer>`, состояние (`Interaction`, `Tween`-ы) в `tree::State`; пока любая анимация идёт — `shell.request_redraw()` и пересчёт на `window::Event::RedrawRequested(now)`; `operate` вызывает `operation.focusable(self.id.as_ref(), layout.bounds(), state)`; фокус через операцию (Tab) — `focus(by_keyboard: true)`; клик мимо фокусированного виджета снимает фокус.
  - Дать кнопкам стабильный `.id(widget::Id)`, исключить disabled из обхода, передавать id в focusable. `Widget::update` не получает тему, поэтому передавать актуальный `Motion` и целевые стили через конструкторы при построении view. Использовать общий снимок темы. Цвета контента наследовать от актуального состояния кнопки.
- [ ] Собрать дерево с двумя активными кнопками и disabled между ними. Прогнать реальные операции next/previous поверх дерева, проверить id и focus_visible, клик мыши и активацию Enter/Space ровно один раз. До реализации `cargo test --lib theme::widget` должен упасть.
- [ ] Реализовать кнопку по `iced_widget/src/button.rs` 0.14 с указанием источника и сохранением лицензии MIT. Проверить `cargo test --lib theme::widget`.
- [ ] Commit: `feat(theme): animated button and keyboard focus`

### Task 7c: Переключатели и слайдер

- Create: `src/theme/widget/{segmented,toggle,checkbox,slider}.rs`, подключить в mod.rs. Применить правила Task 7b к каждому виджету.
  - `fn segmented<'a, M>(theme: &ArcanixTheme, options: Vec<String>, selected: usize, on_select: impl Fn(usize) -> M + 'a) -> Segmented<'a, M>` — дорожка `controls.segment_track` (белый 0.06), «пилюля» цвета `accent` ездит к выбранному варианту (`Tween` позиции за `MotionKind::Base`); цвет каждой части подписи зависит от фактического покрытия движущейся пилюлей. Вне неё — `text_secondary`, внутри — `on_accent` по фону текущего кадра. Рисовать одинаково расположенный текст двумя слоями с взаимно дополнительными масками по скруглённому контуру пилюли. Учитывать частичное перекрытие глифа. Не менять цвет целой подписи при смене индекса; при фокусе ←/→ меняют выбор.
  - `fn toggle<'a, M>(theme: &ArcanixTheme, on: bool, on_toggle: impl Fn(bool) -> M + 'a) -> Toggle<'a, M>` — 40×22, дорожка белый 0.15 / `accent`, ручка 16 белая, сдвиг ручки и цвет дорожки за `MotionKind::Base`; Space переключает.
  - `fn checkbox<'a, M>(theme: &ArcanixTheme, checked: bool, label: impl Into<String>, on_toggle: impl Fn(bool) -> M + 'a) -> Checkbox<'a, M>` — квадрат 18, радиус 5, отмечен — фон `accent` и `Icon::Check` цвета `text_on_accent`; Space переключает.
  - `fn slider<'a, M>(theme: &ArcanixTheme, range: RangeInclusive<f32>, value: f32, step: f32, on_change: impl Fn(f32) -> M + 'a) -> Slider<'a, M>` — дорожка `size.track`, ручка `size.handle`; перетаскивание; `fn slider_key(value: f32, step: f32, range: &RangeInclusive<f32>, key: Named) -> f32` — ←/↓ −шаг, →/↑ +шаг, Home/End — края, с зажатием в диапазон.

- [ ] Добавить тесты до реализации.

```rust
// slider.rs
#[test] fn slider_keys() {
    let r = 0.5..=3.0;
    assert!((slider_key(1.0, 0.1, &r, Named::ArrowRight) - 1.1).abs() < 1e-5);
    assert_eq!(slider_key(2.95, 0.1, &r, Named::ArrowUp), 3.0);
    assert_eq!(slider_key(1.0, 0.1, &r, Named::Home), 0.5);
    assert_eq!(slider_key(1.0, 0.1, &r, Named::End), 3.0);
}
```

- [ ] Расширить тест обхода всеми четырьмя виджетами и text_input. Проверить смену значения клавиатурой, отсутствие двойного события, мгновенное перемещение ручки и сегмента при reduced. Зафиксировать FAIL `cargo test --lib theme::widget`.
- [ ] Добавить src/theme/widget/text_input.rs. Обернуть штатное поле, делегировать layout, события, дерево, операции и ввод текста без второй точки фокуса. Источник фокуса отслеживать при обходе с клавиатуры и нажатии указателя, сверять с фактическим фокусом внутреннего поля. Внешнюю рамку по токенам рисовать только при клавиатурном фокусе. Клик по уже активному полю и потеря фокуса снимают рамку. Использовать обёртку в обеих панелях и «Элементах».
- [ ] Проверить Tab, Shift+Tab, клик до и после Tab, ввод и потерю фокуса поля. Для сегментов проверить движение в обе стороны на 0/25/50/75/100 % пути, включая пересечение буквы и прерывание. Сверить маски и контраст ≥4.5:1 для текста на акценте до сглаживания. На GPU и Eco проверить кадры с акцентами #8FCDFF и #777777.
- [ ] Реализовать виджеты и `slider_key`. Проверить PASS `cargo test --lib theme`.
- [ ] Commit: `feat(theme): segmented control, toggle, checkbox and slider`

### Task 8: Каркас витрины и стекло окна

**Files:**
- Create: `src/glass.rs` (перенос `apply` из `orbit-glass.rs`: DWM, снятие `WS_CAPTION`, материал), `src/bin/arcanix-gallery/main.rs`, `src/bin/arcanix-gallery/appearance.rs`
- Modify: `src/lib.rs` (`pub mod glass;`)

**Interfaces:**
- Consumes: всё из Tasks 2–7 (кнопки, переключатели, тумблер, чекбокс, слайдер — только из `theme::widget`).
- Produces:
  - `orbit_settings::glass::apply(id: window::Id, material: Material) -> Task<bool>` (не Windows — `Task::done(false)`).
  - В витрине: `struct Gallery { theme: ArcanixTheme, win: Option<window::Id>, section: Section, menu: MenuState, dialog: Option<DialogState>, popup: Tween, accent_input: [String; 2], controls: ControlsState }`, `enum Section { Foundations, Controls, Menu, Examples, Motion }` с `Section::ALL`. До соответствующих задач использовать пустые структуры состояний. `ControlsState` хранит выбранный индекс, значение слайдера, флаги и текст поля.
  - `enum Msg { Open(window::Id), Applied(bool), Set(&'static str, Value), AccentInput(PanelInstance, String), AccentSubmit(PanelInstance), Controls(ControlsMsg), Reset, Nav(Section), Drag, Min, Close, Menu(MenuMsg), Dialog(DialogMsg), Popup, Key(keyboard::key::Named), Frame(Instant) }` (`ControlsMsg` — Task 9, `MenuMsg`, `DialogMsg` — Tasks 10–11; до них — пустые перечисления-заглушки).
  - `appearance::panel(gallery: &Gallery, instance: PanelInstance) -> Element<'_, Msg, ArcanixTheme>` — панель «Оформление». PanelInstance::{Sidebar, Example} задаёт префикс всех id, включая поле HEX и прокручиваемую область. Настройки общие, фокус и состояние ввода принадлежат конкретному экземпляру. Черновики HEX индексируются по PanelInstance. Ввод меняет только свой черновик, успешный Enter, пресет и Reset синхронизируют оба.

Окно без системной рамки: своя полоса заголовка (логотип, «Arcanix · Витрина», `Icon::Minimize`/`Icon::Close` с `ButtonClass::TitleBar`, перетаскивание). Слева навигация — строки с иконками `Palette`, `Controls`, `Menu`, `Window`, `Play` и подписями «Основы», «Элементы», «Круговое меню», «Примеры экранов», «Анимации»; выбранная — `selection`. В центре прокручиваемая секция. Справа панель «Оформление» (`ContainerClass::Panel`): материал (`Segment`), акцент (`Swatch` из `accent_presets`, отметка `Icon::Check`) и поле `#RRGGBB` с применением по Enter (ошибка сохраняет текущий акцент, выбор пресета и сброс синхронизируют поле), видимость фона текущего материала (при `Solid` или без DWM — «Фон непрозрачный»), затемнение, скругление (5 `Segment`, подписи из `options[].label`), скорость анимаций (0.5–3, шаг 0.1, подпись `"{:.1}×"`), «Сбросить» (`Secondary`). Инициализация окна, сброс и смена `material` вызывает `glass::apply`. Окно 1280×800, минимум 1100×700. `application(..).theme(|g| g.theme.clone()).font(FONTS[0]).font(FONTS[1]).default_font(theme.font(TextRole::Body).0)`; подписка `window::frames()` — только пока идёт анимация. Глобальные комбинации не перехватывают ввод активного поля или модального окна. Клавиши 1/2/3 — материал, Esc — закрыть диалог, иначе окно. Tab / Shift+Tab — задачи `focus_next` / `focus_previous` из `iced::widget::operation` (обход своих виджетов и поля ввода).

- Windows GPU — до создания потоков и запуска iced перенести из orbit-glass.rs:505–510 установку WGPU_DX12_PRESENTATION_SYSTEM=Visual под cfg(all(windows, feature = "gpu")). В Rust 2024 документировать безопасность unsafe set_var в однопоточном начале main. Перенести decorations: false и transparent: !cfg!(windows) из настроек окна, сохранив размеры витрины. На Windows прозрачность обеспечивает DirectComposition при доступном пути Visual. Для Eco не предполагать поддержку прозрачности. В glass::apply возвращать true только при поддержке альфа-композиции текущим путём вывода и успехе DWM. При неизвестной поддержке или отказе использовать сплошную подложку и скрыть видимость.
- [ ] Изменить vendor/iced_wgpu/src/window/compositor.rs и src/lib.rs. Передавать фактический alpha_mode текущей поверхности из Compositor::present до операции очистки. Вынести преобразование в функцию, принимающую упакованные graphics::color::pack компоненты. Только для PreMultiplied перед LoadOp::Clear умножать RGB на a ровно один раз, альфу оставить без изменения. Сохранить прежнее поведение PostMultiplied, Opaque, снимков вне поверхности и остальных вызовов present. Не менять цвета виджетов и backdrop.
- [ ] До исправления воспроизвести ошибку тестом преобразования в vendored крейте. Проверить при a=0, 0.63 и 1 нулевой, пропорциональный и исходный RGB соответственно, отдельно неизменность других режимов. Запустить cargo test --manifest-path vendor/iced_wgpu/Cargo.toml --lib clear_color. Проверить пиксели окна поверх светлого и тёмного фона в Windows DX12 с учётом формата поверхности и цветового пространства. Снимок внутреннего буфера не проверяет итоговую композицию DWM.
- После Tab и Shift+Tab выполнить операцию по дереву после смены фокуса. Получить bounds активного элемента с запасом на рамку и ближайшего Scrollable, учесть смещение прокрутки, сдвинуть viewport на минимальную величину для показа всей рамки. Не прокручивать фон диалога. При 1100×700 пройти секцию и панель в обоих направлениях, после каждого шага проверить попадание рамки в viewport, включая переход вверх к первому элементу.

- [ ] **Step 1: Write failing tests** (в `main.rs`)

```rust
#[test] fn settings_change_theme_live() {
    let mut g = Gallery::default(); let _ = g.update(Msg::Applied(true));
    let _ = g.update(Msg::Set("roundness", json!("sharp")));
    assert_eq!(g.theme.tokens().radius.window, 12.);
    let _ = g.update(Msg::Set("material", json!("mica")));
    assert!((backdrop(g.theme.tokens(), true).a - 0.73).abs() < 0.001);
    let _ = g.update(Msg::Applied(false));
    assert_eq!(<ArcanixTheme as Base>::base(&g.theme).background_color.a, 1.);
    let _ = g.update(Msg::Reset); assert_eq!(g.theme.tokens().radius.window, 22.);
}
#[test] fn every_section_builds_view() {
    let mut g = Gallery::default();
    for s in Section::ALL { let _ = g.update(Msg::Nav(s)); let _ = g.view(); }
}
```
- [ ] Проверить `AccentInput` + `AccentSubmit` для `#777777`, `#ffffff`, `#000000`, обрезанного и восьмизначного HEX. Проверить синхронизацию с пресетами и Reset. Проверить видимость слайдера в дереве для Solid, Applied(false) и Applied(true) с Mica. Для Reset после Mica проверить повторный запрос Acrylic.
- [ ] **Step 2:** `cargo test --bin arcanix-gallery` — Expected: FAIL.
- [ ] **Step 3:** Реализовать каркас; секции пока — заголовок `TextRole::Display`.
- [ ] **Step 4:** `cargo test --bin arcanix-gallery` — Expected: PASS.
- [ ] **Step 5:** `cargo run --bin arcanix-gallery`: на Windows GPU проверить видимость меняющегося фона за окном и обработку кликов, в Eco и при отказе композиции проверить соответствие реальной прозрачности состоянию панели, материалы и скругления меняются на лету, при «Сплошной» слайдер видимости скрыт.
- [ ] **Step 6:** Commit: `feat(gallery): window shell, glass and live appearance panel`

### Task 9: Секции «Основы» и «Элементы»

**Files:**
- Create: `src/bin/arcanix-gallery/foundations.rs`, `src/bin/arcanix-gallery/controls.rs`

**Interfaces:**
- Consumes: `Gallery`, `Msg`, `ArcanixTheme` и классы.
- Produces: `foundations::view(&ArcanixTheme) -> Element<'_, Msg, ArcanixTheme>`, `controls::view(&Gallery) -> Element<'_, Msg, ArcanixTheme>`.

«Основы»: все цвета темы плитками с именем значения (`window.veil`, `surface.card`, …, `level.critical`) подписью `Caption`; пять ролей текста с размером и весом; все `Icon::ALL` в размерах 16/20/24.

«Элементы»: кнопки `Primary`/`Secondary`/`Ghost` — живые и неактивные (без `on_press`); переключатель из трёх `Segment`; слайдер; `toggler`; `checkbox`; `text_input` с подсказкой; карточка (`Card`); строки списка — обычная и выбранная (`selection`) с `Icon::ChevronRight`; шкалы `progress_bar` с уровнями `Ok` 77 %, `Warn` 40 %, `Critical` 10 %, `Neutral` 100 % и подписями вида «сброс через 25 мин»; значение `TextRole::Value` «19h 38m» в колонке шириной 48 (не переносится). Тумблер, чекбокс, слайдер, переключатель — свои виджеты из Tasks 7b–7c. Каждая группа подписана `Title`, в начале секции — подсказка «Наведите, нажмите или пройдите клавишей Tab, чтобы увидеть состояния». `ControlsMsg` даёт отдельное событие для каждого изменения. Обновлять `ControlsState` в Gallery::update.

- [ ] Реализовать секции. `every_section_builds_view` проверяет только построение дерева. На обоих размерах окна пройти реальный layout и draw в Task 12.
- [ ] **Step 2:** `cargo test --bin arcanix-gallery` — Expected: PASS.
- [ ] **Step 3:** `cargo run --bin arcanix-gallery`: сверить «Основы» и «Элементы» с `docs/superpowers/specs/2026-12-12-arcanix-design-system/arcanix-style-g6.html` при двух акцентах и трёх вариантах скругления.
- [ ] **Step 4:** Commit: `feat(gallery): foundations and controls sections`

### Task 10: Секция «Круговое меню»

**Files:**
- Create: `src/bin/arcanix-gallery/menu.rs`, `src/bin/arcanix-gallery/focusable_menu.rs`

**Interfaces:**
- Consumes: `ArcanixTheme`, `Motion`, `Icon`.
- Produces: `struct MenuState { selected: usize, focus: usize, hover: Option<usize>, pressed: Option<usize>, pop: [Tween; 8], open: Tween }` (`Default` — меню открыто, первый сектор выбран, `Tween::settled(1.)` для open, `Tween::settled(0.)` для каждого pop); `enum MenuMsg { Hover(Option<usize>), Press(usize), Release(Option<usize>), Key(keyboard::key::Named), Open, Close }`; `MenuState::update(&mut self, m: MenuMsg, now: Instant, motion: &Motion)`; `menu::view(&Gallery) -> Element<'_, Msg, ArcanixTheme>`; `fn hit(b: Rectangle, cur: Point, radius: f32, inner: f32, gap_deg: f32) -> Option<usize>`.

Восемь секторов «Таймер, Погода, Музыка, Файлы, Настройки, Питание, Поиск, Календарь» (иконки `Timer`…`Calendar`), радиус 176, зазор 5°, `inner` = `menu.inner`, скругление углов `menu.corner`. Цвета: покой `menu.sector`; наведение `menu.sector_hover` + выезд на `menu.pop`; нажатие `menu.sector_pressed`; выбран `menu.sector_selected` с иконкой `accent`; фокус — обводка `accent` 2. Центр — `menu.hub` с обводкой `line`, иконка `accent` 24, название `Strong`, подпись `Caption` («выбрано» / «Enter — выбрать»). Иконки — `frame.draw_svg` с `icon_handle`, размер 24. Выезд и выбор используют Base, цвет наведения и нажатия — Fast. Переходы вести через Tween из Task 6, при reduced оставлять только прозрачность. Любое отпускание очищает pressed, включая центр, зазор и выход за меню. При потере захвата отменять нажатие. Кнопки «Открыть» и «Закрыть» под меню: открытие — прозрачность 0 → 1 и масштаб `enter_scale` → 1 за `Enter`, закрытие — прозрачность за `Exit`. При `!allows_transform()` — без выезда и масштаба. Клавиатура только при фокусе открытого меню, если событие не обработано виджетом: ←/→ двигают фокус по секторам, Enter выбирает (Tab остаётся за обходом виджетов).

`FocusableMenu` оборачивает Canvas, хранит `Focusable` в `tree::State` и регистрирует ровно одну точку обхода через `operate` со стабильным id открытого меню. `MenuState.focus` — индекс сектора. Только при фокусе обёртки обрабатывать стрелки и Enter, захватывая событие один раз. В закрытом состоянии исключить меню из обхода, при закрытии из меню перевести фокус на «Открыть».

- [ ] **Step 1: Write failing tests**

```rust
#[test] fn hit_regions() {
    let b = Rectangle::new(Point::ORIGIN, Size::new(440., 440.));
    let at = |x, y| hit(b, Point::new(x, y), 176., 82., 5.);
    assert_eq!(at(220., 220.), None); assert_eq!(at(220., 90.), Some(0));
    assert_eq!(at(350., 220.), Some(2)); assert_eq!(at(220., 5.), None);
}
#[test] fn keyboard_moves_focus_and_selects() {
    let mut m = MenuState::default(); let now = Instant::now(); let motion = <ArcanixTheme as Default>::default().motion();
    m.update(MenuMsg::Key(Named::ArrowRight), now, &motion); m.update(MenuMsg::Key(Named::ArrowRight), now, &motion);
    m.update(MenuMsg::Key(Named::Enter), now, &motion); assert_eq!(m.selected, 2);
    for _ in 0..3 { m.update(MenuMsg::Key(Named::ArrowLeft), now, &motion); } assert_eq!(m.focus, 7);
}
#[test] fn press_selects_only_on_release_over_same_sector() {
    let mut m = MenuState::default(); let now = Instant::now(); let motion = <ArcanixTheme as Default>::default().motion();
    m.update(MenuMsg::Press(3), now, &motion); m.update(MenuMsg::Release(Some(4)), now, &motion); assert_eq!(m.selected, 0);
    m.update(MenuMsg::Press(3), now, &motion); m.update(MenuMsg::Release(Some(3)), now, &motion); assert_eq!(m.selected, 3);
    m.update(MenuMsg::Press(2), now, &motion); m.update(MenuMsg::Release(None), now, &motion);
    assert_eq!(m.pressed, None); assert_eq!(m.selected, 3);
}
```
- [ ] Тест `menu_tab_route` через дерево и операции iced — Tab с предыдущего элемента даёт id меню, стрелки и Enter меняют выбор, Tab уводит фокус, стрелки вне меню не меняют сектор, Shift+Tab возвращает фокус. Закрытое меню пропускается.
- [ ] **Step 2:** `cargo test --bin arcanix-gallery menu` — Expected: FAIL.
- [ ] **Step 3:** Реализовать.
- [ ] **Step 4:** `cargo test --bin arcanix-gallery` — Expected: PASS.
- [ ] **Step 5:** `cargo run --bin arcanix-gallery`: наведение, нажатие, выбор мышью и с клавиатуры, «Открыть»/«Закрыть» при скорости 0.5× и 3×; сверить с меню в `arcanix-style-g6.html`.
- [ ] **Step 6:** Commit: `feat(gallery): radial menu section with motion and keyboard`

### Task 11: «Примеры экранов», «Анимации» и защита от стилей мимо темы

**Files:**
- Create: `src/bin/arcanix-gallery/examples.rs`, `src/bin/arcanix-gallery/motion.rs`, `tests/no_raw_styles.rs`

**Interfaces:**
- Consumes: всё выше, `dialog_style`.
- Produces: `struct DialogState { understood: bool }`; `enum DialogMsg { Show, Understood(bool), Cancel, Confirm }`; `examples::view(&Gallery)`, `motion::view(&Gallery)`.

«Примеры экранов»:
- **Лимиты агентов** (по скриншоту пользователя и `arcanix-directions-b2.html`): `Panel` шириной 380 — заголовок «Лимиты агентов», справа «4 мин назад» и `Icon::Refresh`; четыре строки: аватар-буква на `surface_control`, имя и тариф, время, шкала, процент, `ChevronRight` — «Codex · Plus» 45m 0 % `Critical`; «Claude · Pro» 5h 35m 10 % `Critical` (выбрана); «Antigravity» 19h 38m 98 % `Ok`; «Copilot · Free» 19d 8h 100 % `Neutral`. Под списком карточка «Claude» с двумя шкалами: «5h · сброс через 25 мин» 77 % `Ok`, «Неделя · сброс через 5ч 35м» 10 % `Critical`. Данные — константы.
- **Оформление** — вызвать appearance::panel с PanelInstance::Example рядом с постоянной Sidebar. В тесте проверить уникальность всех id в дереве, поочерёдно вызвать focus(id) для каждой копии поля и проверить, что фокус ровно один и ввод обрабатывается один раз.
- **Предупреждение перед запуском кода** — «Показать диалог» открывает модальный слой поверх витрины (`Scrim`, `Dialog`, тема поддерева из `dialog_style()`). Знак Warning цвета Danger, заголовок Title цвета level.critical. Текст примера для стороннего процесса из `2026-12-11-desktop-shell-design.md` фиксирован в коде витрины.

> **Плагин получит доступ к вашему компьютеру**
>
> **Мы не можем контролировать, что плагин будет делать на вашем компьютере.** Он работает с правами вашей учётной записи и может без дополнительного подтверждения читать, изменять и удалять доступные вам файлы, отправлять данные через интернет, скачивать файлы и запускать программы.
>
> **В плагине может быть вирус.** Устанавливайте его, только если доверяете автору.

Показать тестовые имя, версию, источник, «Автор не подтверждён», режим «Процесс» и статус проверки. Чекбокс «Я понимаю риск и хочу продолжить» снят при каждом открытии. Слева «Отмена» (Secondary, начальный фокус), справа «Установить на свой риск» (Primary, отключена до согласия). Подтверждение в витрине только закрывает диалог. Проверять согласие повторно в update. Пока открыт, обход Tab/Shift+Tab циклический внутри модального слоя. Изолировать фон от мыши, прокрутки, клавиш, операций фокуса и горячих клавиш приложения. Esc и «Отмена» закрывают. После закрытия вернуть фокус «Показать диалог».

В модальном слое заменить стандартные `focus_next`/`focus_previous` на `cycle_dialog_focus(reverse: bool) -> Task<Msg>`. Двухпроходная операция собирает только доступные id диалога в порядке чекбокс → Отмена → подтверждение, затем фокусирует соседний id по модулю длины списка. При потере фокуса выбрать «Отмена». Если подтверждение становится недоступным при фокусе на нём, сразу перевести фокус на «Отмена». Обработанный Tab не передавать основной навигации.

«Анимации»: мини-попап из трёх строк и кнопка «Открыть / закрыть»: открытие — прозрачность и сдвиг на `enter_shift` снизу за `Enter`, закрытие — прозрачность за `Exit`. Рядом — текущие длительности `fast/base/enter/exit` в мс при выбранной скорости и строка «Уменьшение движения: включено/выключено».

- [ ] **Step 1: Write failing tests**

```rust
#[test] fn dialog_confirm_requires_consent() {
    let mut g = Gallery::default();
    let _ = g.update(Msg::Dialog(DialogMsg::Show));
    let _ = g.update(Msg::Dialog(DialogMsg::Confirm)); assert!(g.dialog.is_some());
    let _ = g.update(Msg::Dialog(DialogMsg::Understood(true)));
    let _ = g.update(Msg::Dialog(DialogMsg::Confirm)); assert!(g.dialog.is_none());
    let _ = g.update(Msg::Dialog(DialogMsg::Show)); let _ = g.update(Msg::Key(Named::Escape));
    assert!(g.dialog.is_none());
}
```
- [ ] Прогнать открытие через дерево виджетов. Проверить начальный id «Отмена», цикл обоими направлениями до и после отметки, отсутствие реакции фона на клик, прокрутку и 1/2/3, восстановление id инициатора, сброс согласия после повторного Show и недоступность Confirm через Enter без отметки. Проверять id после каждого шага. Без согласия Tab с «Отмена» ведёт на чекбокс, с согласием — на подтверждение и далее на чекбокс. Shift+Tab с чекбокса возвращает на последний доступный элемент. Проверить снятие согласия при фокусе на подтверждении.
- [ ] В `tests/no_raw_styles.rs` написать тесты сканера до реализации. Отрицательные примеры — многострочные и вложенные импорты iced::widget с переименованием, алиасы модулей, квалифицированный вызов, glob-импорт стандартных виджетов, `.style(move |…| …)`, `.style (button::primary)`, литералы Color, Font и Theme после тестового модуля. Положительные — комментарии, строки, классы темы и импорт своих виджетов.
- [ ] Реализовать проверку всех .rs в src кроме точных путей двух старых демо и поддерева src/theme. Обходить через Path, разбирать лексемы с учётом комментариев и строк, раскрывать группы use и простые алиасы. Запретить любые вызовы метода style, сырые цвета, шрифты, встроенные темы и стандартные button/checkbox/toggler/slider. Не отбрасывать хвост после cfg(test). Проверка эвристическая, раскрытие макросов и разрешение типов остаются на ревью.

- [ ] До реализации запустить `cargo test --bin arcanix-gallery dialog` и `cargo test --test no_raw_styles`, подтвердить ожидаемые ошибки.
- [ ] **Step 3:** Реализовать секции.
- [ ] **Step 4:** `cargo test` — Expected: PASS всех тестов крейта, включая `no_raw_styles` и тесты старых демо.
- [ ] **Step 5:** `cargo run --bin arcanix-gallery` и `cargo run --bin arcanix-gallery --no-default-features --features software` (Eco): все секции; диалог читаем при любом акценте и скруглении. Снять скриншоты всех секций для ревью.
- [ ] **Step 6:** Commit: `feat(gallery): screen examples, motion section and raw-style guard`

### Task 12: Приёмка release и бюджет 150 МБ

**Files:** создать `docs/superpowers/reports/arcanix-gallery-release.md` от корня worktree. Сохранить команды измерения, исходные ряды и ссылки на снимки в отчёте.

- [ ] Выполнить `cargo test --locked` и `cargo test --locked --no-default-features --features software`. Собрать в разных каталогах `cargo build --locked --release --bin arcanix-gallery --target-dir target/gpu` и `cargo build --locked --release --no-default-features --features software --bin arcanix-gallery --target-dir target/eco`. Запускать бинарники напрямую, без Cargo.
- [ ] На Windows 11 и Fedora для каждого рендера проверить после реальной отрисовки все пять секций при 1280×800 и 1100×700. Сравнить снимки с макетами. Проверить прокрутку до последнего элемента, отсутствие обрезки и переноса времени, видимость рамки фокуса, Tab/Shift+Tab через панель и секцию, контраст на сплошном фоне и стекле над яркими обоями там, где есть стекло. После завершения анимаций проверить отсутствие постоянных запросов кадров в простое.
- [ ] В GNOME, Plasma и Hyprland выполнить два запуска с включёнными и отключёнными системными анимациями. Проверить источник настройки, индикатор в витрине и отсутствие движения сегмента, ручки и меню при сохранении затухания. Отсутствие интеграции отметить как непрошедшую проверку.
- [ ] Реализовать отдельный диагностический запуск. Добавить выключенную по умолчанию фичу theme-diagnostics в Cargo.toml, src/theme/diagnostics.rs и встроенную фикстуру в src/bin/arcanix-gallery/fixtures/diagnostic.json. Фикстура с другим id, акцентом и низким контрастом level.critical использует штатный набор иконок и толщину. Загружать через parse и from_file до первого view только с фичей и флагом --diagnose-theme. Внешние файлы не читать. Обычная сборка не включает фикстуру и счётчики.
- [ ] Повторить обе команды сборки Task 12 с дополнительным --features theme-diagnostics и отдельными target-dir. Запустить каждый диагностический бинарник с --diagnose-theme в новом процессе. Считать через AtomicUsize реальные разборы default.json, создание встроенного IconSet и обращения к системному адаптеру внутри инициализаторов, отдельно учитывать разбор фикстуры. Вывести счётчики и id темы в stderr после первого кадра, повторного Base::default, открытия предупреждения с fallback и Reset. Проверить изоляцию отката диалога, затем штатную тему после Reset. В конце ожидается по одному выполнению каждой операции и один разбор фикстуры. Проверить, что принудительное повторное создание ресурса выявляется тестом. Финальный замер бюджета проводить на обычных release-бинарниках без диагностики. После Reset выполнить те же 100 циклов меню, попапа и диалога, что в обычном прогоне. Сравнить счётчики создания IconSet и handles до и после циклов при неизменном ключе. Прирост должен быть нулевым.
- [ ] Начать запись до запуска. Собирать одновременные Working Set (Windows) или RSS (Fedora) процесса и его потомков с периодом ≤10 мс, фиксировать создание и завершение процессов, фактический интервал и пропуски. Сверить с пиковыми счётчиками ОС и трассой старта, при расхождении уточнить замер. Пик = max по времени суммы резидентных байт в один момент. Нельзя складывать разновременные максимумы. Отдельно записать GPU и прирост у композитора. Редкие выборки или пропущенные пики не подтверждают прохождение.
- [ ] В обычной release-сборке без счётчиков включить холодный старт и инициализацию графики, пять минут покоя, обход секций, перетаскивание слайдеров, смену материала, 100 циклов открытия и закрытия меню, попапа и диалога в одном процессе. Сравнить остаток после прогрева и после 100 циклов, проверить отсутствие устойчивого роста. Записать ОС, адаптер, драйвер, масштаб, фактический рендер, простой, пик в байтах, остаток и запас до 150 000 000 байт.
- [ ] Для Eco и Accelerated отметить первый показ SVG на холодном старте, включая загрузку базы системных шрифтов. Записать память до первого SVG, пик и остаток после кадра. Отдельно проверить повторный показ Warning после закрытия диалога. Вытеснение кеша рендерера и повторная растеризация допустимы при стабильном наборе handles, отсутствии устойчивого роста и соблюдении общего лимита. Все пики входят в общий замер.
- [ ] Превышение **150 000 000 байт** хотя бы в одном сценарии блокирует приёмку. Найти причину, уменьшить расход и повторить весь сценарий. Непроверенные платформы и режимы отметить явно. Успех витрины подтверждает только этап 1.
- [ ] В отчёте оставить отдельный критерий выпуска полной оболочки. Повторить измерение всей конфигурации по спецификации в Eco, Accelerated и Auto, включая переходы режимов, 4 штатных плагина, по пять минут с треем и видимыми виджетами, два монитора, настройки, импорт, меню с опросом, открытый магазин с холодным и прогретым кешем, обновление и помощник BootRelay. Общий предел тот же. Указать расход пустой оболочки и прибавку каждого плагина. До появления этих компонентов статус полной проверки — «не проверено».
- [ ] Commit: `test(gallery): record release acceptance and peak resident memory`

### Task 13: Запуск витрины по умолчанию

- [ ] После приёмки изменить `default-run` в Cargo.toml на `arcanix-gallery`. Проверить `cargo run` и `cargo run --no-default-features --features software`.
- [ ] Старые демо можно удалить отдельным коммитом после переноса полезных регрессий в библиотеку и витрину. Для каждого из шести исходных тестов указать замену либо объяснить, какую функцию выводим из эксплуатации. При удалении убрать исключения из проверки стилей, проверить ссылки и `cargo test --locked` в обеих конфигурациях. Сохранить библиотеку `orbit_settings` и пользовательские данные.
- [ ] Commit: `chore(gallery): make arcanix-gallery the default binary`
