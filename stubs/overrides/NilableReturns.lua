---@meta _
-- Returns the client leaves out that the upstream sources declare as always there:
-- Blizzard documents them `Nilable = false`, or the wiki page lists fewer than the
-- client returns. Each was checked in the retail client.

-- Both are nil for a unit that doesn't exist, the realm also for one of the
-- player's own realm. The player always exists, and their name is never secret.

---[Documentation](https://warcraft.wiki.gg/wiki/API_UnitName)
---@overload fun(unit: "player"): string, string?
---@param unit UnitToken
---@return secret<string>? unitName nil for a unit that doesn't exist
---@return secret<string>? unitServer nil for a unit of the player's own realm
---@secret-when SecretWhenUnitNameIdentityRestricted Guarded APIs and events produce secret values under regular unit identity secrecy rules, except in PvP when the queried unit is a player.
---@secret-args tainted
---@secret-unless unit player pet
function UnitName(unit) end

---[Documentation](https://warcraft.wiki.gg/wiki/API_UnitNameUnmodified)
---@overload fun(unit: "player"): string, string?
---@param unit UnitToken
---@return secret<string>? unitName nil for a unit that doesn't exist
---@return secret<string>? unitServer nil for a unit of the player's own realm
---@secret-when SecretWhenUnitIdentityRestricted Guarded APIs and events produce secret values when the unit isn't player-controlled or in the party/raid. For compound tokens (eg. 'boss1target'), results are secret if any unit in the chain fails this.
---@secret-args untainted
---@secret-unless unit player pet
function UnitNameUnmodified(unit) end

---Returns nothing for an item that isn't a toy.
---
---[Documentation](https://warcraft.wiki.gg/wiki/API_C_ToyBox.GetToyInfo)
---@param itemID number
---@return number? itemID
---@return string? toyName
---@return number? icon
---@return boolean? isFavorite
---@return boolean? hasFanfare
---@return Enum.ItemQuality? itemQuality
function C_ToyBox.GetToyInfo(itemID) end

---Will request data from the server on a throttle. Returns nothing until it arrives.
---
---[Documentation](https://warcraft.wiki.gg/wiki/API_C_EventScheduler.GetScheduledEvents)
---@return ScheduledEventInfo[]? events
function C_EventScheduler.GetScheduledEvents() end

---Will request data from the server on a throttle. Returns nothing until it arrives.
---
---[Documentation](https://warcraft.wiki.gg/wiki/API_C_EventScheduler.GetOngoingEvents)
---@return OngoingEventInfo[]? events
function C_EventScheduler.GetOngoingEvents() end

---Returns the player's rated PvP stats for a bracket.
---
---[Documentation](https://warcraft.wiki.gg/wiki/API_GetPersonalRatedInfo)
---@param index number
---@return number rating
---@return number seasonBest
---@return number weeklyBest
---@return number seasonPlayed
---@return number seasonWon
---@return number weeklyPlayed
---@return number weeklyWon
---@return number lastWeeksBest
---@return boolean? hasWon
---@return number pvpTier
---@return number? ranking
---@return number roundsSeasonPlayed
---@return number roundsSeasonWon
---@return number roundsWeeklyPlayed
---@return number roundsWeeklyWon
function GetPersonalRatedInfo(index) end

---Returns nothing for a name that isn't a class's file name.
---
---[FrameXML](https://www.townlong-yak.com/framexml/go/GetClassColorObj)
---@param classFilename string
---@return colorRGB? color
function GetClassColorObj(classFilename) end

---[Documentation](https://warcraft.wiki.gg/wiki/API_GetGuildInfo)
---@param unit UnitToken
---@return string? guildName nil for a unit that isn't in a guild
---@return string? guildRankName nil for a unit that isn't in a guild
---@return number guildRankIndex 0 for a unit that isn't in a guild
---@return string? realm nil for a guild of the player's own realm
function GetGuildInfo(unit) end

-- The player always has a GUID and a full name.

---[Documentation](https://warcraft.wiki.gg/wiki/API_UnitGUID)
---@overload fun(unit: "player"): WOWGUID
---@param unit UnitTokenPvPRestrictedForAddOns
---@return secret<WOWGUID>? result nil for a unit that doesn't exist
---@secret-when SecretWhenUnitIdentityRestricted Guarded APIs and events produce secret values when the unit isn't player-controlled or in the party/raid. For compound tokens (eg. 'boss1target'), results are secret if any unit in the chain fails this.
---@secret-args untainted
---@secret-unless unit player pet
function UnitGUID(unit) end

---[Documentation](https://warcraft.wiki.gg/wiki/API_UnitFullName)
---@overload fun(unit: "player"): string, string
---@param unit UnitToken
---@return secret<string>? unitName nil for a unit that doesn't exist
---@return secret<string>? unitServer nil for a unit of the player's own realm
---@secret-when SecretWhenUnitIdentityRestricted Guarded APIs and events produce secret values when the unit isn't player-controlled or in the party/raid. For compound tokens (eg. 'boss1target'), results are secret if any unit in the chain fails this.
---@secret-args untainted
---@secret-unless unit player pet
function UnitFullName(unit) end

---[Documentation](https://warcraft.wiki.gg/wiki/API:GetRaidRosterInfo)
---@param raidIndex number
---@return string? name nil for an index without a member
---@return number rank
---@return number subgroup
---@return number level
---@return string? class nil for an index without a member
---@return string? fileName nil for an index without a member
---@return string? zone
---@return boolean online
---@return boolean isDead
---@return string? role
---@return boolean isML
---@return string combatRole
function GetRaidRosterInfo(raidIndex) end

---@class FrameScriptObject
local FrameScriptObject = {}

---[Documentation](https://warcraft.wiki.gg/wiki/API_FrameScriptObject_GetName)
---@return string? name nil for an unnamed object
---@secret-aspect ObjectName
function FrameScriptObject:GetName() end

---Returns nothing for characters without an active specialization (e.g. below level 10).
---
---[Documentation](https://warcraft.wiki.gg/wiki/API_C_SpecializationInfo.GetSpecialization)
---@param isInspect? boolean
---@param isPet? boolean
---@param specGroupIndex? number
---@return number? specializationIndex nil if no specialization is active
function C_SpecializationInfo.GetSpecialization(isInspect, isPet, specGroupIndex) end

---Deprecated by [C_SpecializationInfo.GetSpecialization](https://warcraft.wiki.gg/wiki/API_C_SpecializationInfo.GetSpecialization)
---
---@deprecated Use `C_SpecializationInfo.GetSpecialization` instead.
---@param isInspect? boolean
---@param isPet? boolean
---@param specGroupIndex? number
---@return number? specializationIndex nil if no specialization is active
function GetSpecialization(isInspect, isPet, specGroupIndex) end
