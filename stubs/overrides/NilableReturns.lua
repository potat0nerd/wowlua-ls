---@meta _
-- Returns the client leaves out that the upstream sources declare as always there:
-- Blizzard documents them `Nilable = false`, or the wiki page lists fewer than the
-- client returns. Each was checked in the retail client.

-- The realm is nil for a unit of the player's own realm.

---[Documentation](https://warcraft.wiki.gg/wiki/API_UnitName)
---@param unit UnitToken
---@return secret<string> unitName
---@return secret<string>? unitServer nil for a unit of the player's own realm
---@secret-when SecretWhenUnitNameIdentityRestricted Guarded APIs and events produce secret values under regular unit identity secrecy rules, except in PvP when the queried unit is a player.
---@secret-args tainted
---@secret-unless unit player pet
function UnitName(unit) end

---[Documentation](https://warcraft.wiki.gg/wiki/API_UnitNameUnmodified)
---@param unit UnitToken
---@return secret<string> unitName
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
