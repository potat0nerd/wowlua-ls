---@diagnostic disable: unused-local, unused-function, create-global, undefined-global, empty-block
-- Code without annotations the checks must leave alone, each beside what they report.

-- ── Values that may be missing ───────────────────────────────────────────────

-- Read through `_G`, a global asks whether the file creating it has loaded.
if not _G.UntypedCopy then print("missing") end

-- A global only Classic has, through a local of the same name.
local GetSpellInfo = GetSpellInfo
if not GetSpellInfo then
    GetSpellInfo = function(id) return id end
end

-- `X = X or default` creates it.
UntypedRegistry = UntypedRegistry or {}

-- A global only a function assigns is nil until it runs.
local function startSession() UntypedSession = { started = true } end
local function hasSession()
    if UntypedSession then return true end
    return false
end
print(startSession, hasSession())

local function restartSession()
    UntypedSession = { started = false }
    if UntypedSession then print("started") end
    -- ^ diag: redundant-condition
end
restartSession()

-- A placeholder method objects override.
UntypedBaseMixin = {}
function UntypedBaseMixin:GetLabel() return nil end
function UntypedBaseMixin:Describe()
    if self:GetLabel() then return "labelled" end
    return "plain"
end

-- Another function assigns a value of unknown type.
local state = false
local function load(saved) state = saved end
local function report()
    if state then print("on") end
end
print(load, report)

-- ── Callbacks ────────────────────────────────────────────────────────────────

-- The nil a comparator falls through to is as good as false.
local rows = { { group = true, name = "a" }, { group = false, name = "b" } }
table.sort(rows, function(a, b)
    if a.group ~= b.group then return a.group end
    if a.group then return a.name < b.name end
end)

-- `xpcall` hands the error to its handler.
xpcall(function() print("x") end, print)
pcall(print)
-- ^ diag: discarded-pcall

-- Still reported.
local always = 5
if always then print(always) end
-- ^ diag: redundant-condition
print(always or 6)
--    ^ diag: redundant-or

-- ── Elements ─────────────────────────────────────────────────────────────────

---@type {size: number}[]
local steps = {}
for i = 2, #steps do
    print(steps[i - 1].size)
end
local turn = 0
local function nextStep()
    turn = turn % #steps + 1
    return steps[turn].size, steps[turn % #steps + 1].size
    --     ^ diag: unchecked-index
end
print(nextStep())
local offsets = { 4, 8 }
print(offsets[1] + offsets[2])
print(offsets[3] + 1)
--    ^ diag: unchecked-index

-- ── Mixins ───────────────────────────────────────────────────────────────────

---@param frame Frame
local function skin(frame) frame:Show() end

-- `self` is the frame the methods are copied into, not the table.
UntypedRowMixin = {}
function UntypedRowMixin:OnLoad() skin(self) end

-- An unknown widget type combined with a template may have the field.
local function makeRow()
    local row = CreateFrame("UntypedWidgetType", nil, UIParent, "UntypedRowTemplate")
    row.entry = 1
    return row
end
print(makeRow())

-- A field written on an untyped parameter may be on any object.
local function tag(frame) frame.untypedTag = true end
local plain = CreateFrame("Frame")
tag(plain)
print(plain.untypedTag)
print(plain.untypedOther)
--          ^ diag: undefined-field

-- A frame lacks too many of a tooltip's methods to name them all.
---@param tip GameTooltip
local function showTip(tip) tip:Show() end
showTip({})
--      ^ diag: missing-fields
--      ^ diag: type-mismatch ~ more

-- ── Lookups ──────────────────────────────────────────────────────────────────

-- An inferred return type doesn't show that the lookup may miss.
local _, ns = ...
ns.Store(1)
if not ns.Find(2) then print("none") end
if not ns.Copy(2) then print("none") end

-- A chain may be what any of its terms is.
local window
local function openWindow()
    window = CreateFrame("Frame")
    window.Header = CreateFrame("Frame", nil, window)
end
local function fitWindow()
    local header = window and window.Header
    if not header then return end
    header:Show()
end
print(openWindow, fitWindow)

-- The game loads this frame's addon on demand.
local journal = _G["EncounterJournal"]
if not journal then print("not loaded") end

-- Which setting a name reads isn't known, so its type isn't every setting's.
local defaults = { size = 1, font = "x", shown = true }
local function setting(saved, name)
    local value = saved[name]
    if value == nil then value = defaults[name] end
    return value
    --     ^ hover: (local) value: any
end
print(setting({}, "size") / 2)
local widths = { small = 1, large = 2 }
local function width(name) return widths[name] end
local tiny = width("small")
--    ^ hover: (local) tiny: number?

-- An event handler's event parameter is typed by the call, not annotated.
CreateFrame("Frame"):SetScript("OnEvent", function(self, event, ...) print(self, event, ...) end)
print(tiny)

-- A comparison with the list's length says whether it has the element.
local function firstStep(i)
    if #steps == 0 then return 0 end
    local size = steps[1].size
    if i <= #steps then size = steps[i].size end
    if #steps > 1 and steps[2].size > size then size = steps[2].size end
    return size + steps[3].size
    --            ^ diag: unchecked-index
end
print(firstStep(1))

-- A check of an element reached through a field holds in the rest of the chain.
local media = { paths = { font = { None = "a" }, sound = { None = 1, Bell = 2 } } }
local function path(source, name)
    if media.paths[source] == nil or media.paths[source][name] == nil then return end
    return media.paths[source] and media.paths[source][name]
end
print(path("font", "None"))

-- Entries stored beside another file's setting don't have the setting's type.
local timer = ns.Options.timer
local function layout(name, stored)
    timer[name] = stored
    local entry = timer[name]
    return entry.width
    --     ^ hover: (local) entry: any
end
print(layout("Main", {}))

-- Entries that are tables of their own keep each one's fields.
local presets = { wide = { width = 1 }, tall = { height = 2 } }
local function preset(name) return presets[name] end
local found = preset("wide")
--    ^ hover: (local) found: {height: number} | {width: number} | nil
print(found)

-- So don't those of a table the file itself puts in a saved variable.
local function setup()
    UntypedRegistry.Timer = UntypedRegistry.Timer or {}
    local saved = UntypedRegistry.Timer
    saved.Enabled = true
    local apply = function(name) return saved[name].font end
    return function(name, stored)
        saved[name] = stored
        return apply(name)
    end
end
print(setup())
