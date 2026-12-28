-- What any file defines on a library or an addon is there however a file reaches it.
local Timer = LibStub("EmbeddedTimer-1.0")
print(Timer:Own(), Timer:FromLocal(), Timer:FromGlobal(), Timer.speed, Timer.label)
print(Timer.Missing)
--          ^ diag: undefined-field
print(EmbeddedTimer:Own(), EmbeddedTimer:FromLocal(), EmbeddedTimer:FromGlobal())
print(EmbeddedTimer.speed, EmbeddedTimer.label, EmbeddedTimer.Missing)
--                                                            ^ diag: undefined-field
Timer:Percent(1, "x")
--               ^ diag: type-mismatch
Timer.Math.Percent("x")
--                 ^ diag: type-mismatch

local Aura = LibStub("EmbeddedAura-1.0")
Aura:Track(5)
--         ^ diag: type-mismatch
print(Aura.version, Aura.Missing)
--                       ^ diag: undefined-field
local Loop = LibStub("EmbeddedLoop-1.0")
Loop:Run()
print(Loop.Missing)
--         ^ diag: undefined-field

local Kit = LibStub("EmbeddedKit-1.0")
Kit:CreateLabel("a")
Kit:Own()
Kit:Declared("x")
--           ^ diag: type-mismatch
print(Kit.saved, Kit.Schedules, Kit.lastLabel, Kit.Language.Register("x"), Kit.Language.version)
print(Kit.Missing)
--        ^ diag: undefined-field
EmbeddedKit:CreateLabel("a")
EmbeddedKit:Own()
EmbeddedKit:Declared(1)
print(EmbeddedKit.saved, EmbeddedKit.Schedules, EmbeddedKit.Language.version, EmbeddedKit.Missing)
--                                                                                        ^ diag: undefined-field

local Codec = LibStub("EmbeddedCodec-1.0")
print(Codec:SafeRead("x"), Codec:Direct("x"), Codec.Static("x"), Codec.OnlyOther)
--                                                                     ^ diag: undefined-field
local Other = LibStub("EmbeddedCodecTwo-1.0")
print(Other:OnlyOther(), Other.SafeRead)
--                             ^ diag: undefined-field

local Field = LibStub("EmbeddedField-1.0")
print(Field:FromField(), Field:FromAlias(), Field.count, Field.Missing)
--                                                             ^ diag: undefined-field

-- Their other functions aren't known, so none is reported missing.
local Widget = LibStub("EmbeddedWidget-1.0")
Widget:AddTag()
Widget:Own()
print(Widget.list, LibStub("EmbeddedKeyed-1.0").Mixed, LibStub("EmbeddedKeyed-1.0"):Own())
print(LibStub("EmbeddedBoxed-1.0"):FromBox(), LibStub("EmbeddedPassed-1.0"):FromParameter())
LibStub("EmbeddedCallbacks-1.0").RegisterCallback({}, "Event", function() end)
print(LibStub("EmbeddedSecond-1.0"):Own(), LibStub("EmbeddedSecond-1.0").Other)

-- Neither are those of a library or an addon no file here creates.
local Absent = LibStub("EmbeddedAbsent-1.0")
function Absent:Added() end
print(Absent:Added(), Absent:Known(), Absent.other)
local AbsentAddon = LibStub("AceAddon-3.0"):GetAddon("EmbeddedAbsentAddon")
function AbsentAddon:Added() end
print(AbsentAddon:Added(), AbsentAddon:Known(), AbsentAddon.other)
