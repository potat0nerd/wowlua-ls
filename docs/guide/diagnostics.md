# Diagnostics

Diagnostics run as you type. Each has a **code** (like `type-mismatch` or `unused-local`) that you use to suppress or configure it, and a severity:

- **Error**: syntax errors, and `safety-limit` when analysis of a file stopped early
- **Warning**: likely a bug or an annotation problem
- **Hint**: code quality suggestions, unused variables, style issues

[All Diagnostics](/reference/diagnostics) lists every code.

## Quick fixes

Many diagnostics offer **quick fixes** (code actions — the lightbulb / <kbd>Ctrl</kbd>+<kbd>.</kbd> in most editors). Every diagnostic also offers the three suppression actions (disable on this line / for this line above / for this file), and codes with two or more fixable instances get a "Fix all in this file" action.

| Diagnostic | Quick fix |
| --- | --- |
| `undefined-global` | Add `local` declaration · Add to allowed **read** globals in `.wowluarc.json` |
| `create-global` | Add `local` declaration · Add to allowed **write** globals in `.wowluarc.json` |
| `undefined-field` / `inject-field` | Add `---@field` to the class |
| `missing-fields` | Fill required fields with placeholders |
| `missing-parameter` | Add a `nil` argument |
| `redundant-parameter` | Remove the extra argument(s) |
| `redundant-return` | Remove the redundant `return` |
| `redundant-value` / `redundant-return-value` | Remove the surplus value(s) |
| `not-precedence` | Add parentheses (around the comparison, or around `not`) |
| `ambiguity-1` | Add parentheses around the `or` |
| `newline-call` | End the line above with `;` |
| `syntax` | Replace another language's spelling (`!=`, `&&`, `\|\|`, `!`, `+=`, `++`, `//` and `/* */` comments, `=` in a condition), or add a missing `then`, `do` or `,` |
| `count-down-loop` | Add an explicit `-1` step |
| `wrong-flavor-api` | Wrap in a `WOW_PROJECT_ID` flavor guard |
| `invalid-op` | Provide an `or 0` / `or ""` fallback for a possibly-nil operand |
| `secret-*` | Wrap the statement in a `canaccessvalue` guard (`canaccessallvalues` for several values) |
| type-mismatch family | Insert an `--[[@as T]]` cast |
| `unused-local` | Prefix the name with `_` |
| `incomplete-signature-doc` | Generate the missing `@param` / `@return` annotations |
| `trailing-space` | Remove the trailing whitespace |

The config-editing fixes (`undefined-global`, `create-global`) only appear when a `.wowluarc.json` governs the file. The `wrong-flavor-api` guard checks `WOW_PROJECT_ID` against each flavor that runs the code and has the API: `WOW_PROJECT_MAINLINE` (Retail), `WOW_PROJECT_CLASSIC` (Classic Era), `WOW_PROJECT_CAMELOT` (Forever). It isn't offered when Classic is among them, since Classic spans several expansion constants. The `secret-*` guard is offered only when each flagged value is a name or field chain and the statement is a call, assignment, `if`, `while`, or `repeat` (not a `local` declaration or `return`).

Two rewrites are offered without a diagnostic: with the cursor on an argument or parameter, swapping it with its neighbor (callers of a function whose parameters you swap aren't changed), and with JSON selected, converting it to a Lua table.

## Suppressing diagnostics

### Inline

Suppress a diagnostic on the same line by appending `disable-line` at the end:

```lua
local unused = computeSomething() ---@diagnostic disable-line: unused-local
```

When the diagnostic lands on an annotation line itself (for example `class-shadows-builtin` on a `---@class`), append the directive to that same comment line:

```lua
---@class Frame ---@diagnostic disable-line: class-shadows-builtin
---@field extra string
```

### Previous line

```lua
---@diagnostic disable-next-line: unused-local
local unused = computeSomething()
```

A reason may follow the directive, after `#` or `--`:

```lua
---@diagnostic disable-next-line: unused-local # read by the debugger
local unused = computeSomething()
```

### Per-block

```lua
---@diagnostic disable: create-global
MY_GLOBAL = true
OTHER_GLOBAL = false
---@diagnostic enable: create-global
```

### Per-project

In `.wowluarc.json`:

```json
{
  "diagnostics": {
    "disable": ["inject-field", "unused-local"]
  }
}
```

### LuaLS compatibility aliases

Some LuaLS codes, such as `invisible`, `param-type-mismatch` and `lowercase-global`, work in suppressions too: see [LuaLS compatibility aliases](/reference/diagnostics#luals-compatibility-aliases).

## Syntax diagnostics

### `syntax` <Badge type="danger" text="Error" />

Code the game can't load. Lua stops at the first error, so nothing in the file runs:

```lua
local slots = { "head" "chest" } -- syntax: expected `,` or `}`

print(#slots)
```

Syntax from other languages (`!=`, `+=`, `// comment`) has a [quick fix](#quick-fixes).

### `newline-call` <Badge type="danger" text="Error" />

A `(` that starts a line, after a line it could be calling. Lua can't tell the two apart and won't load the file:

```lua
local frame = CreateFrame("Frame")
(frame or UIParent):Show() -- newline-call: reads as CreateFrame("Frame")(frame or UIParent)
```

End the first line with `;`, which is what the quick fix does. If it is a call, put the `(` on the same line.

## Type safety diagnostics

### `type-mismatch` <Badge type="warning" text="Warning" />

Argument type doesn't match the function's `@param` annotation:

```lua
---@param name string
function greet(name) end

greet(42) -- type-mismatch: expected string, got number
```

A `table<K, V>` whose keys can't be numbers doesn't fit a list parameter, so `table.insert`, `table.sort` and `ipairs` report one:

```lua
---@type table<string, string>
local byName = {}
table.insert(byName, "foo") -- type-mismatch: expected string[], got table<string, string>
```

A function with `@overload`s is checked against the signature the call matches. A call that matches none is checked against the one with the fewest mismatched arguments, so an argument only another signature rejects isn't reported.

A string or number written in the call is checked by its value against a literal type, so `"x"` doesn't satisfy `"A"|"B"|"C"` and `4` doesn't satisfy `1|2|3`. A `string` or `number` variable is accepted, since it may hold any member. The same goes for a returned value against `@return` (`return-mismatch`, `grouped-return-mismatch`), a field write or table constructor field against `@field` (`field-type-mismatch`), and a reassignment against `@type` (`assign-type-mismatch`). A literal argument also picks between overloads: `pick(2)` matches `fun(button: 2)` rather than `fun(button: 1)`.

Where the game reads a string argument without regard to case, any casing is accepted: `frame:SetPoint("topleft")`, `CreateTexture(nil, "overlay")` and `GetInventorySlotInfo("MainHandSlot")` are fine. This covers anchor points, draw layers, frame strata, text justification, orientation, animation looping and types, click registrations, frame types and inventory slot names. Other string enums, such as blend modes and tooltip anchors, must match exactly. See [Case-insensitive aliases](/reference/annotations#case-insensitive-aliases).

### `return-mismatch` <Badge type="warning" text="Warning" />

Return type doesn't match the function's `@return` annotation:

```lua
---@return string
function getName()
    return 42 -- return-mismatch
end
```

### `field-type-mismatch` <Badge type="warning" text="Warning" />

Assignment to a field doesn't match its `@field` type:

```lua
---@class Config
---@field name string

---@type Config
local cfg = {}
cfg.name = 42 -- field-type-mismatch
```

The variable's class can also come from a call's `@return` (`local cfg = LoadConfig()`).

Also reported for a key or value written into a table that doesn't fit its declared `table<K, V>` or `T[]` type:

```lua
---@type string[]
local names = {}
names[#names + 1] = 42 -- field-type-mismatch: expected string, got number

---@type table<string, number>
local counts = {}
counts[1] = 5 -- field-type-mismatch: expected string for the key, got number
```

### `assign-type-mismatch` <Badge type="warning" text="Warning" />

Reassignment doesn't match the variable's `@type` annotation:

```lua
---@type string
local x = "hello"
x = 42 -- assign-type-mismatch
```

### `generic-constraint-mismatch` <Badge type="warning" text="Warning" />

Generic argument doesn't satisfy the class constraint:

```lua
---@class Box<T: number|string>

---@type Box<boolean> -- generic-constraint-mismatch
local b = {}
```

The same check applies to constrained parameterized aliases (`@alias Name<T: Constraint> ...`):

```lua
---@class Frame
---@alias Wrapper<T: Frame> { value: T }

---@type Wrapper<number> -- generic-constraint-mismatch
local w = {}
```

### `param-constraint-mismatch` <Badge type="warning" text="Warning" />

A method marked `@requires T: Constraint` is called on a receiver whose class type parameter `T` doesn't satisfy the constraint:

```lua
---@class Toggle<T>
local Toggle = {}

---@requires T: boolean
function Toggle:Flip() end

---@type Toggle<string>
local label = {}
label:Flip() -- param-constraint-mismatch: Flip() requires `T` to be `boolean`, but it is `string`
```

Call the method only on receivers whose type argument satisfies the constraint (a `Toggle<boolean>` here), or widen the `@requires` constraint if the method works for other types too.

### `need-check-nil` <Badge type="warning" text="Warning" /> <Badge type="info" text="Off by default" />

Field/method access on a possibly-nil value:

```lua
---@param name string?
function greet(name)
    print(name:upper()) -- need-check-nil
end
```

A possibly-nil argument for a parameter that doesn't accept nil is reported here too, rather than as `type-mismatch`.

Enable in `.wowluarc.json`: `"diagnostics": { "enable": ["need-check-nil"] }`

### `nil-index` <Badge type="warning" text="Warning" /> <Badge type="info" text="Off by default" />

Bracket-indexing a table with a key that may be `nil`. Writing to `t[nil]` is a runtime error (`table index is nil`):

```lua
local seen = {}

---@param name string?
local function markSeen(name)
    seen[name] = true -- nil-index: possibly-nil table key of type `string?`
end

markSeen("Thrall")
```

Check the key first (`if name then seen[name] = true end`), or declare the parameter non-optional if it never receives `nil`.

Enable in `.wowluarc.json`: `"diagnostics": { "enable": ["nil-index"] }`

### `grouped-return-mismatch` <Badge type="warning" text="Warning" />

Return values don't match any declared tuple-union case:

```lua
---@return (string, number) | (nil, nil)
function example()
    return "hello", nil -- grouped-return-mismatch
end
```

## Argument diagnostics

### `missing-parameter` <Badge type="warning" text="Warning" />

Required argument not provided:

```lua
---@param a number
---@param b number
function add(a, b) end

add(1) -- missing-parameter: b
```

An argument at the end can be left out when its type allows `nil`, as that of an optional parameter (`b?`) or of `any` does. The game's own functions are the exception for `any`: some raise an error without the argument.

### `redundant-parameter` <Badge type="warning" text="Warning" />

Extra arguments beyond what the function accepts:

```lua
---@param x number
function single(x) end

single(1, 2) -- redundant-parameter
```

### `cannot-call` <Badge type="warning" text="Warning" />

Calling a value whose type is known to be non-callable:

```lua
---@type table
local tbl = {}
tbl() -- cannot-call: cannot call a value of type 'table'

---@type number
local n = 5
n() -- cannot-call
```

A table given a metatable with [`__call`](/guide/metatables#call-metamethod) can be called, also when another file sets the metatable.

### `invalid-op` <Badge type="warning" text="Warning" /> <Badge type="info" text="Off by default" />

Arithmetic, concatenation, or a `<`/`>`/`<=`/`>=` comparison applied to incompatible types, or `#` applied to a value that has no length. Common when `+` is used instead of `..` for string concatenation:

```lua
error("Missing context: " + tostring(field))
-- invalid-op: cannot apply '+' to 'string' and 'string' (use '..' to concatenate)

local x = true + 1
-- invalid-op: cannot apply '+' to 'true' and 'number'

local count = 3
print(count > "5")
-- invalid-op: cannot apply '>' to 'number' and 'string'
```

Enable in `.wowluarc.json`: `"diagnostics": { "enable": ["invalid-op"] }`

### `invalid-format` <Badge type="warning" text="Warning" /> <Badge type="info" text="Off by default" />

A `string.format` format that is malformed, or doesn't fit the values passed with it: there are too few of them, one is never used, or one has the wrong type:

```lua
local name, count = "Linen Cloth", 3

print(string.format("%s x%d", name)) -- invalid-format: format needs 2 values, but gets 1
print(string.format("Looted: ", name)) -- invalid-format: format doesn't use this argument
print(string.format("%s x%d", count, name)) -- invalid-format: '%d' takes a number
print(string.format("%s x%d", name, count)) -- fine
```

Only formats written as a string literal are checked.

Enable in `.wowluarc.json`: `"diagnostics": { "enable": ["invalid-format"] }`

### `invalid-pattern` <Badge type="warning" text="Warning" /> <Badge type="info" text="Off by default" />

A malformed pattern passed to `find`, `match`, `gmatch` or `gsub`, or a `gsub` replacement naming a capture the pattern doesn't have. Either is an error when the call runs:

```lua
local text = "12 (rare)"

print(text:match("(%d+")) -- invalid-pattern: the capture isn't closed
print(text:gsub("(%d+)", "%2")) -- invalid-pattern: there is no second capture
print(text:find("(", 1, true)) -- fine: a plain search takes any text
```

Write `%(` to match a parenthesis. Only patterns written as a string literal are checked.

Enable in `.wowluarc.json`: `"diagnostics": { "enable": ["invalid-pattern"] }`

### `expanded-argument` <Badge type="warning" text="Warning" /> <Badge type="info" text="Off by default" />

A call that returns several values, as the last argument of `table.insert` or `tonumber`. All of its values are passed on, and the second changes what the function does:

```lua
---@return string name
---@return string realm
local function owner()
    return "Thrall", "Orgrimmar"
end

local names = {}
table.insert(names, owner()) -- expanded-argument: "Thrall" is taken as the position
table.insert(names, (owner())) -- fine: parentheses keep only the first value
```

Enable in `.wowluarc.json`: `"diagnostics": { "enable": ["expanded-argument"] }`

### `method-without-self` <Badge type="warning" text="Warning" /> <Badge type="info" text="Off by default" />

A method passed as a callback that is called without arguments, so that its `self` is `nil`:

```lua
local Timer = { ticks = 0 }

function Timer:Tick()
    self.ticks = self.ticks + 1
end

C_Timer.After(1, Timer.Tick) -- method-without-self
C_Timer.After(1, function() Timer:Tick() end) -- fine
```

`pcall(Timer.Tick)` is reported too. `pcall(Timer.Tick, Timer)` passes the object.

Enable in `.wowluarc.json`: `"diagnostics": { "enable": ["method-without-self"] }`

## Return diagnostics

### `missing-return-value` <Badge type="warning" text="Warning" />

Return with fewer values than declared:

```lua
---@return string, number
function getInfo()
    return "hello" -- missing-return-value
end
```

### `missing-return` <Badge type="warning" text="Warning" />

Function with `@return` but no return statement on some paths:

```lua
---@param name string?
---@return string
function getName(name)
    if name then
        return name
    end
    -- missing-return (falls off without returning)
end
```

A function that ends in a call to `error()`, or to a function tagged [`@noreturn`](/reference/annotations#metadata-annotations), doesn't fall off the end. Falling off the end is fine when every return is optional (`string?`) or variadic (`...T`).

### `redundant-return-value` <Badge type="warning" text="Warning" />

Returning more values than declared:

```lua
---@return string
function getName()
    return "hello", 42 -- redundant-return-value
end
```

### `implicit-nil-return` <Badge type="tip" text="Hint" /> <Badge type="info" text="Off by default" />

Bare `return` in a function with all-optional `@return` types:

```lua
---@param loaded boolean
---@return string?
function maybeName(loaded)
    if not loaded then return end -- implicit-nil-return
    return "name"
end
```

## Global and field diagnostics

### `undefined-global` <Badge type="warning" text="Warning" />

Reference to an unresolved global name:

```lua
print(MyUnknownGlobal) -- undefined-global
```

For globals provided by other addons or libraries not in stubs, add them to [`globals.read`](/guide/configuration#globals) in `.wowluarc.json`. That section also lists the globals allowed without configuration, such as ones written through `_G["PREFIX" .. key]`.

### `undefined-field` <Badge type="warning" text="Warning" />

Accessing a field that doesn't exist on a `@class`:

```lua
---@class Player
---@field name string

---@type Player
local p = {}
print(p.level) -- undefined-field
```

An anonymous table shape in an annotation lists all of its fields, so it is
checked the same way:

```lua
---@param opts {name: string, size?: number}
local function create(opts)
    print(opts.color) -- undefined-field
end
```

A field read used as a **defensive existence check** is not flagged: the left
operand of `and`/`or`, the condition of an `if`/`while`, and the access that such
a guard protects:

```lua
local nodeID = button.GetNodeID and button:GetNodeID() -- no undefined-field
if frame.SetBackdrop then
    frame:SetBackdrop(nil) -- guarded by the condition: no undefined-field
end
local cache = obj.Custom or obj.Fallback -- the `or` fallback idiom
```

A deeper access on a now-known field is still checked, so genuine typos are not
hidden: `if obj.cfg then obj.cfg.typo end` still flags `typo`.

An intersection type declared on a variable (`---@type`, `---@param`, or an
`--[[@as]]` cast) is checked against all of its members:

```lua
---@type Frame & {test: boolean}
local frame = CreateFrame("Frame")
print(frame.test)   -- no undefined-field
frame:NonExisting() -- undefined-field
```

A frame created from a template (`CreateFrame("Frame", nil, nil, "BackdropTemplate")`)
or returned by `Mixin()` has an intersection type too, but is not checked: such
frames commonly receive members at runtime from XML key values and template
scripts.

### `inject-field` <Badge type="tip" text="Hint" />

Setting a field not declared on a `@class`:

```lua
---@class Player
---@field name string

---@type Player
local p = {}
p.level = 10 -- inject-field
```

A call's result that you define a method on (`local mod = NewMod()` followed by
`function mod:OnEvent()`) holds the fields written through it, like a local
declared `---@class Mod : Base`, so writing one isn't reported.

### `duplicate-set-field` <Badge type="warning" text="Warning" />

A `@class` field is overwritten before anything reads its previous value, so the first value is thrown away. Usually a copy-paste slip where the second line meant another field:

```lua
---@class Point
---@field x number
---@field y number

---@param px number
---@param py number
---@return Point
local function makePoint(px, py)
    local p = { x = 0, y = 0 } --[[@as Point]]
    p.x = px
    p.x = py -- duplicate-set-field: field 'x' already set on 'Point'
    return p
end

print(makePoint(1, 2).y)
```

Fix the field name, or delete the assignment that's overwritten. Only writes separated by nothing but assignments to other tables' fields are reported, and not when one of those assignments reads the field or uses the table (`q.z = p.x`, `q.z = p`).

### `create-global` <Badge type="warning" text="Warning" />

Creating a global variable (assignment or function definition without `local`):

```lua
MyGlobal = true -- create-global
function GlobalFunc() end -- create-global
```

Suppress with `globals.write` in `.wowluarc.json`.

### `overwritten-global` <Badge type="warning" text="Warning" /> <Badge type="info" text="Off by default" />

Assigning to a function or table of the game replaces it for every addon and for the game's own interface:

```lua
SendChatMessage = function() end -- overwritten-global
```

If you meant a variable of your own, declare it `local`. To run code whenever the game's function is called, use `hooksecurefunc`. Keeping what is there (`Name = Name or {}`) isn't reported, and neither are the names in `globals.write`.

Enable in `.wowluarc.json`: `"diagnostics": { "enable": ["overwritten-global"] }`

### `missing-fields` <Badge type="warning" text="Warning" />

Missing required fields when constructing a `@class` table:

```lua
---@class Config
---@field name string
---@field debug boolean

---@type Config
local cfg = { name = "test" } -- missing-fields: debug
```

### `duplicate-index` <Badge type="warning" text="Warning" />

The same key appears twice in one table constructor. Only the last value is kept:

```lua
local defaults = {
    width = 100,
    height = 50,
    width = 200, -- duplicate-index: duplicate field 'width'
}

print(defaults.width, defaults.height)
```

Named keys (`width = …`) and string keys in brackets (`["width"] = …`) are both checked. Remove the entry you don't want.

## Annotation diagnostics

### `invalid-class-parent` <Badge type="warning" text="Warning" />

Inheriting from something that has no fields to inherit, such as a literal or a union:

```lua
---@class Lit : "foo"        -- invalid-class-parent
---@class Union : 1 | 2 | 3  -- invalid-class-parent

---@class Size : number      -- invalid-class-parent: a number has no fields
---@field width number
```

A class whose only parent is `number`, `string`, `boolean` or another basic type, and which declares nothing else, is a name for that type, like an [opaque alias](/reference/annotations#opaque-aliases). It isn't reported:

```lua
---@class SpellID : number

---@param spell SpellID
local function cast(spell) end

cast(1234)
```

### `undefined-doc-class` <Badge type="warning" text="Warning" />

Undefined parent in `@class Foo : Parent`:

```lua
---@class Child : NonexistentParent -- undefined-doc-class
```

### `undefined-doc-name` <Badge type="warning" text="Warning" />

Undefined type name in any annotation:

```lua
---@param x NonexistentType -- undefined-doc-name
function foo(x) end
```

A missing type marked optional (`NonexistentType?`) types its value `any` (`any?` for a `@param`), so the values passed or assigned to it aren't type-checked.

### `unknown-cast-variable` <Badge type="warning" text="Warning" />

`@cast` names a variable that isn't in scope, so the cast has no effect:

```lua
local parent = frame:GetParent()
---@cast parnet Frame -- unknown-cast-variable (typo: should be 'parent')
```

### `cast-type-mismatch` <Badge type="warning" text="Warning" />

`@cast` gives a variable a type that no value of its declared type has:

```lua
---@param name string
local function greet(name)
    ---@cast name number -- cast-type-mismatch
end
```

Only a variable with a `@type` or `@param` is checked, and a cast to a wider or narrower type is fine. To force one anyway, cast to `any` first.

### `undefined-doc-param` <Badge type="warning" text="Warning" />

`@param` name doesn't match any function parameter:

```lua
---@param nme string -- undefined-doc-param (typo: should be 'name')
function greet(name) end
```

### `duplicate-doc-param` / `duplicate-doc-field` / `duplicate-doc-alias` <Badge type="warning" text="Warning" />

Duplicate annotation declarations.

### `circle-doc-class` <Badge type="warning" text="Warning" />

Circular inheritance chain:

```lua
---@class A : B
---@class B : A -- circle-doc-class
```

### `malformed-annotation` <Badge type="warning" text="Warning" />

Unknown or incomplete `---@` annotation.

### `unknown-diag-code` <Badge type="warning" text="Warning" />

Unknown code in `@diagnostic` directives.

### `doc-field-no-class` <Badge type="warning" text="Warning" />

A `@field` that isn't in the same comment block as a `@class` (or `@enum`), so it belongs to no class and is ignored. The `---@field` line is reported:

```lua
---@field name string
local settings = { name = "default" }

print(settings.name)
```

Put the `@class` line at the top of the block. A blank line ends a comment block, so a `@field` separated from its `@class` by one is reported too.

### `doc-func-no-function` <Badge type="warning" text="Warning" />

A function annotation (`@param`, `@return`, `@overload`, `@generic`, `@nodiscard`, `@deprecated`, …) that isn't attached to a function, so it has no effect. Typically the annotation was left behind when code moved. Here the `---@param` line is reported, since it sits above a variable rather than above `log`:

```lua
---@param msg string
local prefix = "[MyAddon] "

local function log(msg)
    print(prefix .. msg)
end

log("loaded")
```

Move the annotation to the comment block directly above the function it describes (`local function`, `function M.name`, `M.name = function`, or a function passed as a call argument). `@overload`, `@deprecated`, and `@constructor` are also allowed in a `@class` block, and `@param` in an `@event` block.

### `nil-table-key` <Badge type="warning" text="Warning" />

A `table<K, V>` type whose key type includes `nil`. A Lua table can't have a `nil` key, so the annotation describes a table that can't exist. The annotation line is reported:

```lua
---@type table<string?, number>
local scores = {}

scores.Thrall = 10
```

Drop the `?` from the key type (`table<string, number>`). If lookups may use a missing key, guard the key where you index instead.

### `mixed-enum-values` <Badge type="warning" text="Warning" />

An `@enum` whose values aren't all numbers or all strings. An enum is compatible with `number` or with `string`, depending on its values, and can't be both. The `---@enum` line is reported:

```lua
---@enum Quality
local Quality = {
    Common = 1,
    Rare = "rare",
}

print(Quality.Common)
```

Make the values all one type. If what you need is the set of keys and the values are data, use [`@enum (key)`](/guide/classes#key-based-enums-enum-key), which this check doesn't apply to.

### `redundant-class-generic` <Badge type="warning" text="Warning" />

A method on a generic class redeclares the class's type parameter with `@generic`, or declares `@param self` with it. Both are redundant: the class's `T` is already in scope in its methods' annotations. Here the `---@generic T` line is reported:

```lua
---@class Stack<T>
local Stack = {}

---@generic T
---@param value T
function Stack:Push(value) end
```

Delete the `@generic` line (and any `@param self Stack<T>`).

### `duplicate-constructor` <Badge type="warning" text="Warning" />

A `@class` block names more than one constructor. Each `@constructor` line after the first is reported:

```lua
---@class Widget
---@constructor New
---@constructor Create
local Widget = {}

function Widget:New() end
function Widget:Create() end
```

A class has one constructor. Keep the `@constructor` line for the method that initializes instances.

### `constructor-return` <Badge type="warning" text="Warning" />

A constructor has a `@return` annotation other than `@return self`. A `@constructor` method initializes `self`, and calling the class (`Widget(...)`) produces an instance of the class, so a declared return type contradicts it:

```lua
---@class Widget
---@field name string
local Widget = {}

---@constructor
---@param name string
---@return boolean
function Widget:Init(name) -- constructor-return
    self.name = name
    return true
end
```

Remove the `@return` line, or write `@return self` for a constructor that returns the instance. A subclass method that overrides an inherited constructor is checked too.

### `builds-field-not-self` <Badge type="warning" text="Warning" />

A [`@builds-field`](/guide/builder-pattern) method declares `@return ClassName` instead of `@return self`. The builder pattern carries the fields added so far through `self`, so returning the plain class type loses them:

```lua
---@class QueryBuilder
local QueryBuilder = {}

---@param name string
---@builds-field 1 string
---@return QueryBuilder
function QueryBuilder:AddColumn(name) -- builds-field-not-self
    return self
end
```

Change the return annotation to `@return self`.

### `return-self-class-name` <Badge type="tip" text="Hint" />

A method returns `self` but its annotation names the class (`@return ClassName`) instead of `@return self`:

```lua
---@class TextBuffer
local TextBuffer = {}

---@param text string
---@return TextBuffer
function TextBuffer:Append(text) -- return-self-class-name
    print(text)
    return self
end
```

With `@return self`, a call on a subclass instance returns the subclass type, so chained calls keep its fields and methods. It's only reported when the method actually returns bare `self` somewhere; a method returning another instance of the class (`return self.parent`) is left alone.

### `incomplete-signature-doc` <Badge type="tip" text="Hint" /> <Badge type="info" text="Off by default" />

A function has some `@param`/`@return` annotations but not all of them: a parameter without `@param`, or a function that returns a value without `@return`:

```lua
---@param name string
local function greet(name, greeting) -- incomplete-signature-doc (on `greeting`)
    print(greeting .. ", " .. name)
end

greet("Jaina", "Hello")
```

Functions with no annotations at all aren't reported (see `missing-param-annotation` for those), and neither are parameters that [take their type from the method they override](/guide/classes#overriding-methods). The quick fix generates the missing annotations.

Enable in `.wowluarc.json`: `"diagnostics": { "enable": ["incomplete-signature-doc"] }`

### `missing-param-annotation` / `missing-return-annotation` <Badge type="tip" text="Hint" /> <Badge type="info" text="Off by default" />

A function other files can call has a parameter without `@param` (`missing-param-annotation`, on the parameter), or returns a value without `@return` (`missing-return-annotation`, on the `function` keyword). Unlike `incomplete-signature-doc`, these fire on functions with no annotations at all:

```lua
---@class Inventory
---@field items table<number, number>
local Inventory = { items = {} }

function Inventory:Count(itemID) -- missing-param-annotation, missing-return-annotation
    return self.items[itemID] or 0
end
```

Only functions reachable from other files are checked: globals, and functions on a global table, a `@class`, or the addon namespace. `local function`s, anonymous functions, and functions on a table that never leaves its file are skipped. See the [reference](/reference/diagnostics#missing-param-annotation-missing-return-annotation) for the full rules.

Enable in `.wowluarc.json`: `"diagnostics": { "enable": ["missing-param-annotation", "missing-return-annotation"] }`

## Code quality diagnostics

### `unused-local` <Badge type="tip" text="Hint" />

Unreferenced local variable. An unused local function (`local function f()` or `local f = function() end`) reports `unused-function` instead.

### `unused-function` <Badge type="tip" text="Hint" /> <Badge type="info" text="Off by default" />

A function (global, method, or local) that nothing in the workspace references. Enable with `"diagnostics": { "enable": ["unused-function"] }` in `.wowluarc.json`. See the [reference](/reference/diagnostics#unused-function) for what counts as a reference.

### `unused-vararg` <Badge type="tip" text="Hint" /> <Badge type="info" text="Off by default" />

A function declares `...` but its body never uses it:

```lua
local function log(msg, ...) -- unused-vararg
    print(msg)
end

log("loaded", 1, 2)
```

Remove the `...`: Lua drops extra arguments to a function without one, so callers don't need to change.

Enable in `.wowluarc.json`: `"diagnostics": { "enable": ["unused-vararg"] }`

### `redefined-local` <Badge type="warning" text="Warning" />

Same-scope local variable redefinition.

### `shadowed-local` <Badge type="tip" text="Hint" />

Local variable shadows a variable from an outer scope. Fires for `local` declarations, for-loop variables, and function parameters. Suppressed for `_`-prefixed names.

### `redundant-value` <Badge type="warning" text="Warning" />

An assignment has more values than variables. The extra values are evaluated and dropped:

```lua
local width, height = 100, 50, 25 -- redundant-value: 3 value(s) assigned to 2 variable(s)

print(width, height)
```

Remove the extra value, or add the variable it was meant for. The quick fix removes the surplus values.

### `unbalanced-assignments` <Badge type="warning" text="Warning" />

An assignment has more variables than values, so the last variables get `nil`. Also reported when the last value is a call that returns fewer values than the variables it fills:

```lua
local x, y, z = 1, 2 -- unbalanced-assignments: 3 variable(s) but only 2 value(s)

---@return number, number
local function cursorPosition()
    return 0, 0
end

local cx, cy, scale = cursorPosition() -- unbalanced-assignments

print(x, y, z, cx, cy, scale)
```

Supply the missing value, writing `nil` if that's intended (`local x, y, z = 1, 2, nil`), or drop the extra variable. `local a, b` with no values at all isn't reported.

### `redundant-or` / `redundant-and` <Badge type="tip" text="Hint" /> <Badge type="info" text="Off by default" />

An `or` whose left side is never falsy, so its right side never runs (`redundant-or`), or an `and` whose left side is never truthy (its right side never runs) or never falsy (the `and` does nothing) (`redundant-and`):

```lua
---@param options table
---@param count number
local function configure(options, count)
    options = options or {} -- redundant-or: left side is always truthy (`table`)
    return count and count > 0 -- redundant-and: left side is always truthy (`number`)
end

print(configure({}, 1))
```

Either the fallback is dead code, or the annotation is wrong: if callers may pass `nil`, declare the parameter optional (`table?`). The `x and y or z` idiom isn't reported for its `or`.

Enable in `.wowluarc.json`: `"diagnostics": { "enable": ["redundant-or", "redundant-and"] }`

### `redundant-condition` <Badge type="tip" text="Hint" /> <Badge type="info" text="Off by default" />

An `if`, `elseif`, `while`, or `repeat … until` condition that is always true or always false:

```lua
---@param frame Frame
---@param level number
local function refresh(frame, level)
    if frame then -- redundant-condition: condition is always truthy (`Frame`)
        frame:Show()
    end
    if level == "max" then -- redundant-condition: a number never equals a string
        frame:Hide()
    end
end

refresh(UIParent, 1)
```

As with `redundant-or`, the condition is either dead code or a sign the annotation is wrong. `while true do` and `repeat … until false` aren't reported. See the [reference](/reference/diagnostics#redundant-condition) for every pattern it detects.

Enable in `.wowluarc.json`: `"diagnostics": { "enable": ["redundant-condition"] }`

### `non-boolean-condition` <Badge type="warning" text="Warning" /> <Badge type="info" text="Off by default" />

An `if`, `elseif`, `while`, or `repeat … until` condition that isn't a `boolean`, so it depends on which values Lua takes as true:

```lua
---@param name string?
---@param shown boolean
local function describe(name, shown)
    if name then -- non-boolean-condition: use `name ~= nil`
        print(name)
    end
    if not name or shown then -- non-boolean-condition: use `name == nil`
        print("unnamed")
    end
    if name ~= nil and shown then -- fine
        print(name)
    end
end

describe("Thrall", true)
```

A `boolean?` is flagged too, as `nil` and `false` are different values: write `x == true`. Boolean conversions such as `not not x` and `x and true or false` are checked in assignments and returns too. Ordinary fallbacks like `name or "unnamed"`, aren't reported. See the [reference](/reference/diagnostics#non-boolean-condition) for the details.

Enable in `.wowluarc.json`: `"diagnostics": { "enable": ["non-boolean-condition"] }`

### `unreachable-code` / `code-after-break` <Badge type="tip" text="Hint" />

Code after `return` or `break`. In the same block that is also a syntax error, since the game won't load the file: write `do return end` to leave a function early while debugging.

### `deprecated` <Badge type="warning" text="Warning" />

Call to a function marked `@deprecated`.

### `discard-returns` <Badge type="warning" text="Warning" />

Ignoring the return value of a `@nodiscard` function.

### `not-precedence` <Badge type="tip" text="Hint" />

`not x < y` parses as `(not x) < y`, which is almost certainly not what you meant.

### `ambiguity-1` <Badge type="warning" text="Warning" />

Arithmetic and `..` bind tighter than `or`, so the default after them is never used:

```lua
local total = count + bonus or 0   -- ambiguity-1: (count + bonus) or 0
local total = count + (bonus or 0) -- what was meant
```

A default in front of an operation becomes its first operand. That's reported when it's a number something is added to, or does nothing there:

```lua
local width = size or 0 + 20         -- ambiguity-1: size or (0 + 20)
local label = name or "" .. suffix   -- ambiguity-1: name or ("" .. suffix)
local spell = name or "Spell " .. id -- fine: the default is "Spell 42"
```

### `unnecessary-assert` <Badge type="warning" text="Warning" /> <Badge type="info" text="Off by default" />

`assert` of a value whose type is always truthy, so it never fails.

### `count-down-loop` <Badge type="warning" text="Warning" />

Numeric for-loop step direction doesn't match start/end:

```lua
for i = 10, 1 do -- count-down-loop: needs step -1
    print(i)
end
```

### `loop-variable-assignment` <Badge type="warning" text="Warning" /> <Badge type="info" text="Off by default" />

Assigning to the variable of a numeric `for` doesn't change the loop, which counts on from its own copy:

```lua
for i = 1, 10 do
    if i == 5 then
        i = 8 -- loop-variable-assignment: the next pass still has 6
    end
    print(i)
end
```

To skip ahead, use a `while` loop.

Enable in `.wowluarc.json`: `"diagnostics": { "enable": ["loop-variable-assignment"] }`

### `modified-in-loop` <Badge type="warning" text="Warning" /> <Badge type="info" text="Off by default" />

Removing from, or adding to, the table a loop is going through makes the loop skip elements, repeat them, or never end:

```lua
local queue = { "a", "b", "c" }

for i, name in ipairs(queue) do
    if name ~= "c" then
        table.remove(queue, i) -- modified-in-loop: skips the element after it
    end
end

for i = #queue, 1, -1 do -- fine: what moves has been visited
    if queue[i] ~= "c" then
        table.remove(queue, i)
    end
end
```

Giving the table a new key during `pairs` is reported too: collect the keys, and add them after the loop. Changing or clearing (`= nil`) the current entry is fine, and so is a change the loop ends right after (`table.remove(queue, i) break`).

Enable in `.wowluarc.json`: `"diagnostics": { "enable": ["modified-in-loop"] }`

### `infinite-loop` <Badge type="warning" text="Warning" /> <Badge type="info" text="Off by default" />

A loop whose condition nothing in the loop changes. Once it repeats it never ends, and the game hangs until it stops the script:

```lua
local function countDown(seconds)
    while seconds > 0 do -- infinite-loop: `seconds` never changes
        print(seconds)
    end
end

countDown(3)
```

`while true do` isn't reported, nor is a loop that is left with `break`, `return` or `error`.

Enable in `.wowluarc.json`: `"diagnostics": { "enable": ["infinite-loop"] }`

### `infinite-recursion` <Badge type="warning" text="Warning" /> <Badge type="info" text="Off by default" />

A function that calls itself before anything could stop it:

```lua
local Panel = {}

function Panel:Refresh()
    print("refreshing")
    self:Refresh() -- infinite-recursion
end

Panel:Refresh()
```

Enable in `.wowluarc.json`: `"diagnostics": { "enable": ["infinite-recursion"] }`

### `duplicate-condition` <Badge type="warning" text="Warning" /> <Badge type="info" text="Off by default" />

An `elseif` with the condition of an earlier branch, which never runs, or the same operand twice in one `and` or `or`:

```lua
local function describe(level)
    if level == 1 then
        return "novice"
    elseif level == 1 then -- duplicate-condition
        return "expert"
    elseif level == 2 or level == 2 then -- duplicate-condition
        return "adept"
    end
end

print(describe(2))
```

Enable in `.wowluarc.json`: `"diagnostics": { "enable": ["duplicate-condition"] }`

### `identical-branches` <Badge type="warning" text="Warning" /> <Badge type="info" text="Off by default" />

An `if` with an `else` where every branch does the same:

```lua
local function reaction(isEnemy)
    if isEnemy then -- identical-branches
        return "hostile"
    else
        return "hostile"
    end
end

print(reaction(true))
```

Enable in `.wowluarc.json`: `"diagnostics": { "enable": ["identical-branches"] }`

### `constant-comparison` <Badge type="warning" text="Warning" /> <Badge type="info" text="Off by default" />

An `==` or `~=` between values that can never be equal, such as a number and a string, or anything and a new table:

```lua
---@param level number
---@param items table
local function inspect(level, items)
    local isMax = level == "max" -- constant-comparison
    local isEmpty = items == {} -- constant-comparison: use `next(items) == nil`
    return isMax, isEmpty
end

print(inspect(80, {}))
```

In the condition of an `if` or a loop, [`redundant-condition`](#redundant-condition) reports it instead.

Enable in `.wowluarc.json`: `"diagnostics": { "enable": ["constant-comparison"] }`

### `falsy-ternary` <Badge type="warning" text="Warning" /> <Badge type="info" text="Off by default" />

`a and b or c` gives `c` whenever `b` is `nil` or `false`, even if `a` is true:

```lua
---@param hidden boolean
local function visibility(hidden)
    return hidden and false or true -- falsy-ternary: always true
end

print(visibility(true))
```

Use an `if`, or turn the test around (`not hidden and true or false`).

Enable in `.wowluarc.json`: `"diagnostics": { "enable": ["falsy-ternary"] }`

### `self-assignment` <Badge type="warning" text="Warning" /> <Badge type="info" text="Off by default" />

A variable assigned to itself, usually a field name left out:

```lua
local function resize(frame, width, height)
    frame.width = width
    height = height -- self-assignment: meant `frame.height`
end

resize({}, 10, 20)
```

Enable in `.wowluarc.json`: `"diagnostics": { "enable": ["self-assignment"] }`

### `nil-in-list` <Badge type="warning" text="Warning" /> <Badge type="info" text="Off by default" />

A `nil` between the elements of a table used as a list. `ipairs` stops at it, and `#` may count up to it or past it:

```lua
local slots = { "head", nil, "chest" } -- nil-in-list

for _, slot in ipairs(slots) do
    print(slot) -- only "head"
end
```

Enable in `.wowluarc.json`: `"diagnostics": { "enable": ["nil-in-list"] }`

### `invalid-sort-comparator` <Badge type="warning" text="Warning" /> <Badge type="info" text="Off by default" />

A `table.sort` comparator that is true for equal elements. Sorting with one can fail with "invalid order function for sorting":

```lua
local scores = { 3, 1, 3 }

table.sort(scores, function(a, b) return a <= b end) -- invalid-sort-comparator: use '<'
```

Enable in `.wowluarc.json`: `"diagnostics": { "enable": ["invalid-sort-comparator"] }`

### `discarded-pcall` <Badge type="warning" text="Warning" /> <Badge type="info" text="Off by default" />

A `pcall` whose result isn't used, so an error in the function it calls goes unseen:

```lua
local function load()
    error("no settings")
end

pcall(load) -- discarded-pcall

local ok, message = pcall(load) -- fine
if not ok then
    print(message)
end
```

Enable in `.wowluarc.json`: `"diagnostics": { "enable": ["discarded-pcall"] }`

### `map-as-list` <Badge type="warning" text="Warning" />

`#` or `ipairs` on a table that has no number keys. The length is always 0, and the loop never runs:

```lua
---@type table<string, number>
local prices = { sword = 10, shield = 25 }

print(#prices) -- map-as-list
for name, price in ipairs(prices) do -- map-as-list
    print(name, price)
end
for name, price in pairs(prices) do -- fine
    print(name, price)
end
```

### `unchecked-index` <Badge type="warning" text="Warning" /> <Badge type="info" text="Off by default" />

Using an element of a list or dictionary without checking that it is there. If it isn't, using it is an error:

```lua
---@param names string[]
---@param i number
local function greet(names, i)
    print("Hi, " .. names[i]) -- unchecked-index
    if names[i] then
        print("Hi, " .. names[i]) -- fine
    end
end

greet({ "Thrall" }, 2)
```

A comparison with the list's length (`if i <= #names then`) counts as a check, and an element the loop is at, or one the table was written with, needs none.

Enable in `.wowluarc.json`: `"diagnostics": { "enable": ["unchecked-index"] }`

## Style diagnostics

### `empty-block` <Badge type="tip" text="Hint" />

Empty `if`/`while`/`for`/`repeat` body. Suppressed if the body contains a comment.

### `redundant-return` <Badge type="tip" text="Hint" />

Bare `return` as the last statement of a function's top block.

### `trailing-space` <Badge type="tip" text="Hint" />

Line ends with whitespace.

## WoW-specific diagnostics

### `wrong-flavor-api` <Badge type="warning" text="Warning" />

API call not available in all declared project flavors. See [Flavor Filtering](/guide/flavor-filtering).

### `secret-arithmetic` / `secret-comparison` / `secret-condition` / `secret-table-key` / `secret-argument` / `secret-access` <Badge type="warning" text="Warning" />

Retail 12.x only. Flags operations that error when a value is secret: arithmetic, comparisons (including numeric `for` bounds), testing a secret boolean, using it as a table key, passing it to an API that rejects secrets from addon code (most of the API, `math.*` included), and indexing it (`name:upper()` included), calling it, or taking its length. Guard with `canaccessvalue` or `issecretvalue`. See [Secret Values](/guide/secrets).

### `unknown-event` <Badge type="warning" text="Warning" /> <Badge type="info" text="Off by default" />

An event the game doesn't have, passed to `RegisterEvent` or a similar method. The game raises an error for it:

```lua
local frame = CreateFrame("Frame")
frame:RegisterEvent("PLAYER_LOGN") -- unknown-event: unknown event 'PLAYER_LOGN'
```

Event names complete inside the string. As in the game, upper and lower case are the same.

Enable in `.wowluarc.json`: `"diagnostics": { "enable": ["unknown-event"] }`

### `unknown-script` <Badge type="warning" text="Warning" /> <Badge type="info" text="Off by default" />

A script handler no widget has, passed to `SetScript`, `HookScript` or a similar method:

```lua
local button = CreateFrame("Button")
button:SetScript("OnClik", print) -- unknown-script: unknown script type 'OnClik'
```

A handler that only other widgets have (`OnClick` on a plain `Frame`) isn't reported.

Enable in `.wowluarc.json`: `"diagnostics": { "enable": ["unknown-script"] }`

### `call-any` <Badge type="warning" text="Warning" /> <Badge type="info" text="Off by default" />

Warns when the function or method being called has type `any`. A nil check still allows numbers, strings and other values that cannot be called. Declare a function type or check the value before calling it.

```lua
---@param object table
local function register(object)
    object:RegisterEvent("PLAYER_LOGIN") -- call-any

    if type(object.RegisterEvent) == "function" then
        object:RegisterEvent("PLAYER_LOGIN") -- OK
    end
end
```

Enable `call-any` in `diagnostics.enable`. The separate `index-any` diagnostic checks whether the receiver can be indexed.

### `index-any` <Badge type="warning" text="Warning" /> <Badge type="info" text="Off by default" />

Indexing, writing a field of, or calling a method on a value typed `any`, or a parameter without an annotation. If it turns out to be a number, boolean, function or `nil`, that errors.

```lua
---@param v any
local function name(v)
    if v then return v.name end                    -- index-any: `v` could be a number
    if type(v) == "table" then return v.name end   -- fine
end
```

Check `type(v) == "table"` first, or give the value a type. `canaccessvalue` and `issecretvalue` don't clear it: they say whether a value is secret, not what it is. Of a chain such as `v.a.b`, the first unproven value is reported.

### `secret-any` <Badge type="warning" text="Warning" /> <Badge type="info" text="Off by default" />

Retail only. Holds values typed `any`, and parameters without an annotation, to the same rules: either accepts a secret, and nothing in the type says so afterwards.

```lua
---@param v any
local function isFive(v)
    return v == 5 -- secret-any
end
```

Guard with `canaccessvalue(v)`, or give the value a type. See [Values typed `any`](/guide/secrets#values-typed-any).

### `access-private` / `access-protected` / `access-package` <Badge type="warning" text="Warning" />

Accessing a private, protected or package field from outside its visibility scope.

### `unknown-callback-event` <Badge type="warning" text="Warning" /> <Badge type="info" text="Off by default" />

An event name passed to a callback registry's `RegisterCallback`, `TriggerEvent`, or similar method that the registry never declared with `GenerateCallbackEvents`. Usually a typo in the event name:

```lua
local _, ns = ...

ns.Events = CreateFromMixins(CallbackRegistryMixin)
ns.Events:OnLoad()
ns.Events:GenerateCallbackEvents({ "ItemAdded", "ItemRemoved" })

ns.Events:RegisterCallback("ItemAded", function() end) -- unknown-callback-event
```

Correct the name, or add it to the `GenerateCallbackEvents` list. Event names complete inside the string, so picking from the completion list avoids the typo. Only string literals are checked, and a registry whose event list can't be fully resolved isn't checked at all. See [`@callback-event-arg`](/reference/annotations#callback-event-arg-n) for which registries are recognized.

Enable in `.wowluarc.json`: `"diagnostics": { "enable": ["unknown-callback-event"] }`

### `class-shadows-builtin` <Badge type="warning" text="Warning" />

A workspace `@class` with its own `@field`s uses the name of a built-in WoW API class. Its fields are merged into the built-in class, so every value of that type appears to have them: with this declaration, `CreateFrame("Button").label` reads as a `string` anywhere in the workspace, though no real button has one. The `---@class` line is reported:

```lua
---@class Button
---@field label string
---@field onClick fun()
```

Rename the class (`MyAddonButton`). Declaring a built-in name with no `@field`s, as mixins and frame-typing idioms do, isn't reported. If you mean to extend the built-in type, suppress it on the `@class` line with `---@diagnostic disable-line: class-shadows-builtin`.

## Analysis limits

### `safety-limit` <Badge type="danger" text="Error" />

Analysis of the file stopped early because it hit an internal limit, so some types and diagnostics in the file may be missing. It's reported at the top of the file, except for an expression chained about 10,000 operations long (`a + b + c …`, `t.a.b.c…`), which is reported where it's cut off and isn't analyzed past that point. These limits are far beyond hand-written code; generated files are what reach them.

Split the long expression into smaller pieces. For generated data you don't need checked, move the file into a [`library`](/guide/configuration#library) directory, or disable the code for the file with `---@diagnostic disable: safety-limit` at the top.

## UI XML diagnostics

These apply to an addon's `.xml` files. See [XML Files](/guide/xml-files) for everything else the server does there. Turn one off for a line with a comment above it:

```xml
<!-- @diagnostic disable-next-line: xml-undefined-template -->
<Frame name="MyAddonFrame" inherits="TemplateOfAnotherAddon"/>
```

### `xml-syntax` <Badge type="danger" text="Error" />

The file isn't well-formed XML, so the game loads none of it: a tag is never closed, a value has no closing quote, an attribute is given twice, a comment holds `--`, or a `<` or `&` isn't written `&lt;` or `&amp;`. Lua that doesn't parse in a `<Script>`, a script handler or a key binding is reported under this code too.

### `xml-unknown-element` / `xml-misplaced-element` <Badge type="warning" text="Warning" />

An element that the game doesn't have, or that can't be where it is:

```xml
<Frame name="MyAddonFrame">
    <Texture parentKey="Background"/>
    <!-- ⚠ `<Texture>` can't be directly in `<Frame>` -->
</Frame>
```

Textures and font strings go in `<Layers><Layer>`.

### `xml-unknown-attribute` / `xml-missing-attribute` / `xml-invalid-value` <Badge type="warning" text="Warning" />

An attribute the element doesn't have, one it needs, or a value it doesn't take. The rules are the ones of Blizzard's own schema, for the [flavors](/guide/flavor-filtering) your addon is for: with several, a problem is reported only if all of them have it. The one addition is a frame's `hidden="1"` or `virtual="1"`: the game takes `1` for `true` in other attributes, but not in those two.

```xml
<Frame name="MyAddonFrame" drawLayer="ARTWORK" frameStrata="TOP"/>
<!-- ⚠ `<Frame>` has no `drawLayer` attribute -->
<!-- ⚠ `TOP` isn't a value of `frameStrata` -->
```

### `xml-nonexistent-file` <Badge type="warning" text="Warning" />

The `file` of a `<Script>` or `<Include>` doesn't exist. As the game does, the server looks in the XML file's folder first, then in the addon's.

### `xml-undefined-template` / `xml-undefined-mixin` / `xml-undefined-handler` <Badge type="warning" text="Warning" />

A name that nothing defines: a template or font in `inherits`, a table in `mixin`, or a script handler's `function` or `method`. Blizzard's are all known. A frame or font also needs its template declared above it. Inside another template, the order doesn't matter. If another addon defines it, add that addon as a [`library`](/guide/configuration#library), or its globals to [`globals.read`](/guide/configuration#globals).

## Strict typing diagnostics <Badge type="tip" text="Hint" />

These are off by default. They mark every value whose type is unknown (no type at all, `any`, or `any?`), so you can find the gaps in your type coverage:

| Code | Fires on |
|---|---|
| `unknown-param-type` | A parameter, including `_` and `self`, or a reassignment of one |
| `unknown-return-type` | A returned value, even in a function with an `@return` annotation, or a file's annotated return value |
| `unknown-local-type` | A `local`, `for`, or global variable, or a reassignment of one. One declared `---@type T` keeps that type, whatever is assigned to it |
| `unknown-field-type` | A class field's assigned value, or its `---@field` type |

An explicit `any` annotation (`---@param x any`, `---@return any`, `---@type any` on a declaration, `---@field name any`) is reported as "is annotated `any`".

Enable in `.wowluarc.json`:

```json
{
  "diagnostics": {
    "enable": ["unknown-param-type", "unknown-return-type"]
  }
}
```
