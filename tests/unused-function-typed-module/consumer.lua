---@diagnostic disable: unused-local
---@type string, CustomHost
local _, Host = ...

---@type CustomAlertsModule
local Mod = Host:GetModule("CustomAlerts")

local loaded = Mod:IsLoaded()
--    ^ hover: (local) loaded: boolean
local unlisted = Mod:UnlistedOnClass()
--    ^ hover: (local) unlisted: number
Mod:UsedAliased()
local panel, declared, extra = Mod:Bootstrap()

local Inline = Host:GetModule("InlineName") --[[@as InlineMod]]
local ran = Inline:Run()
--    ^ hover: (local) ran: string

local opt = LibStub:GetLibrary("OptionalLib")
local ping = opt:Ping()
--    ^ hover: (local) ping: number

local frame = CreateFrame("Frame")
local leaked = frame.LeakedOnFrame
--                   ^ diag: undefined-field
