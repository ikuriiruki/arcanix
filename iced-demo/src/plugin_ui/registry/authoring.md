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
