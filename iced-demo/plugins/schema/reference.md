# Arcanix plugin UI 1.0

## XML syntax

| Vue | Arcanix | Meaning |
| --- | --- | --- |
| `:value="x"` | `expr-value="x"` | attribute computed by an expression |
| `@click="…"` | `on-click="…"` | event handler (see Local state and gestures) |
| `v-model="x"` | `bind-value="x"` | two-way binding to `settings.*` or `local.*` |
| `v-if` / `v-else-if` / `v-else` | `if` / `else-if` / `else="true"` | conditionals |
| `v-for` + `:key` | `for` + `key` | repetition |
| component prop `:account="a"` | `prop-account="a"` | component props (expression) |

This preview supports **local bindings only**. Never bind a secret. The only secret query is `settings.has('field')`.
Use a single window or component root with one body. Declare local and local-types together as JSON objects. Components are called by tag name with only declared prop-… expressions and structural directives; calls have no children. Keep if/else-if/else adjacent. Never combine a branch and a loop. A repeat needs a stable unique string key. No editable inputs in repeats.

Use plain XML without namespaces, DTDs or processing instructions. Only the five predefined XML entities are allowed. Put all text in attributes. For each text slot choose one literal, expr-… or …-id (a literal Fluent id) with optional …-args (JSON mapping names to expressions). A time takes exactly one UTC at or timer id; a time text-id receives the formatted $time. Never construct markup, paths, SVG, theme tokens or Fluent ids from data. Literal paths and dynamic ids must resolve in the package.

Use at most one value source per property: literal, expression or binding. Segments and select use JSON arrays of distinct nonempty values and equally many literal Fluent labels. Values must belong to those choices. A slider has a finite increasing range, a positive step and an in-range value. Input values match their text/number type. An action element is a button, not an automatic effect. Only an activated click can authorize a final action or open effect; this preview records effects without executing them.

The XSD supports local component names with a lax unqualified child wildcard. Embedded Schematron adds cross-attribute and sibling checks. Always run arcanix-check for package-specific names, resources, typed expressions, data and constraints that XML Schema cannot express.

Theme icons: `timer`, `cloud`, `music`, `folder`, `settings`, `power`, `search`, `calendar`, `check`, `minimize`, `close`, `refresh`, `chevron-right`, `palette`, `controls`, `menu`, `window`, `play`, `activity`.

## Registry

### `window`: 1..1 children
- `format` 1 required
- `kind` popup/window/settings required
- `local` Json
- `local-types` Json

### `component`: 1..1 children
- `format` 1 required
- `name` Segment required
- `props` Text

### `column`: 0..* children
- `gap` s/m/l
- `padding` s/m/l
- `align` start/center/end
- `fill` none/width/height/both

### `stack` = `column`: 0..* children
- `gap` s/m/l
- `padding` s/m/l
- `align` start/center/end
- `fill` none/width/height/both

### `row`: 0..* children
- `gap` s/m/l
- `padding` s/m/l
- `align` start/center/end
- `fill` none/width/height/both

### `card`: 0..* children
- `gap` s/m/l
- `padding` s/m/l
- `align` start/center/end
- `fill` none/width/height/both

### `list`: 0..* children
- `gap` s/m/l
- `padding` s/m/l
- `align` start/center/end
- `fill` none/width/height/both

### `scroll`: 1..1 children
- `padding` s/m/l
- `fill` none/width/height/both

### `spacer`: 0..0 children
- `fill` none/width/height/both

### `divider`: 0..0 children

### `text`: 0..0 children
- `text` TextSlot required expr
- `text-id` FluentId
- `text-args` Args
- `role` title/body/caption/strong=body
- `tone` primary/secondary=primary

### `icon`: 0..0 children
- `name` Icon required expr

### `image`: 0..0 children
- `src` Image required expr

### `value`: 0..0 children
- `number` Number required expr
- `format` number/percent=number
- `role` title/body/caption/strong=body
- `tone` primary/secondary=primary

### `meter`: 0..0 children
- `label` TextSlot expr
- `label-id` FluentId
- `label-args` Args
- `caption` TextSlot expr
- `caption-id` FluentId
- `caption-args` Args
- `amount` Percent required expr
- `level` ok/warn/critical/neutral/accent=accent expr

### `progress`: 0..0 children
- `amount` Percent required expr
- `level` ok/warn/critical/neutral/accent=accent expr

### `time`: 0..0 children
- `at` Utc expr
- `timer` NonEmpty
- `mode` until/ago/duration/countdown=until
- `text-id` FluentId
- `text-args` Args
- `role` title/body/caption/strong=body
- `tone` primary/secondary=primary

### `badge`: 0..0 children
- `text` TextSlot required expr
- `text-id` FluentId
- `text-args` Args
- `level` ok/warn/critical/neutral/accent=neutral expr

### `skeleton`: 0..0 children

### `detail`: 0..0 children, `on-click`
- `tile` Image required expr
- `title` TextSlot required expr
- `title-id` FluentId
- `title-args` Args
- `secondary` TextSlot expr
- `secondary-id` FluentId
- `secondary-args` Args
- `reset` Utc required expr
- `amount` Percent required expr
- `level` ok/warn/critical/neutral/accent required expr
- `selected` Bool=false expr
- `enabled` Bool=true expr

### `button`: 0..0 children, `on-click`
- `text` TextSlot required expr
- `text-id` FluentId
- `text-args` Args
- `icon` Icon expr
- `variant` glow/primary/secondary/quiet=secondary
- `enabled` Bool=true expr

### `action` = `button`: 0..0 children, `on-click`
- `text` TextSlot required expr
- `text-id` FluentId
- `text-args` Args
- `icon` Icon expr
- `variant` glow/primary/secondary/quiet=secondary
- `enabled` Bool=true expr

### `toggle`: 0..0 children, `on-change`
- `value` Bool required expr bind
- `text` TextSlot expr
- `text-id` FluentId
- `text-args` Args
- `enabled` Bool=true expr

### `checkbox`: 0..0 children, `on-change`
- `value` Bool required expr bind
- `text` TextSlot expr
- `text-id` FluentId
- `text-args` Args
- `enabled` Bool=true expr

### `segments`: 0..0 children, `on-change`
- `value` NonEmpty required expr bind
- `values` Choices required
- `labels` Labels required
- `enabled` Bool=true expr

### `select`: 0..0 children, `on-change`
- `value` NonEmpty required expr bind
- `values` Choices required
- `labels` Labels required
- `enabled` Bool=true expr

### `slider`: 0..0 children, `on-change`
- `value` Number required expr bind
- `min` Number=0 expr
- `max` Number=100 expr
- `step` Positive=1 expr
- `enabled` Bool=true expr

### `input`: 0..0 children, `on-input`
- `type` text/number=text
- `value` Input required expr bind
- `enabled` Bool=true expr

### `grid`: reserved, unavailable in this preview.

### `tabs`: reserved, unavailable in this preview.

### `secret`: reserved, unavailable in this preview.

### `header`: reserved, unavailable in this preview.

### `slot`: reserved, unavailable in this preview.
