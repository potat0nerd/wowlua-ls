-- What any file defines on an addon object is there however a file reaches it.
local AceAddon = LibStub("AceAddon-3.0")
local named = AceAddon:GetAddon("EmbeddedNamed")
named:Own()
named:Part()
print(named.size, named.Missing)
--                      ^ diag: undefined-field
EmbeddedNamed:Own()
EmbeddedNamed:Part()
print(EmbeddedNamed.size, EmbeddedNamed.Missing)
--                                      ^ diag: undefined-field

local renamed = AceAddon:GetAddon("EmbeddedRenamed")
renamed:Own()
renamed:Part()
renamed:RegisterEvent("PLAYER_LOGIN")
print(renamed.shown, renamed.Missing)
--                           ^ diag: undefined-field
EmbeddedOther:Own()
EmbeddedOther:Part()
print(EmbeddedOther.shown, EmbeddedOther.Missing)
--                                       ^ diag: undefined-field

local assigned = AceAddon:GetAddon("EmbeddedAssignedName")
assigned:Own()
assigned:Part()
print(assigned.Missing)
--             ^ diag: undefined-field
EmbeddedAssigned:Own()
EmbeddedAssigned:Part()

local hidden = AceAddon:GetAddon("EmbeddedHidden")
hidden:Own()
hidden:Part()
print(hidden.value, hidden.Missing)
--                         ^ diag: undefined-field

local _, ns = ...
local kept = AceAddon:GetAddon("EmbeddedKept")
kept:Own()
kept:Part()
print(kept.opened, ns.kept.opened, kept.Missing, ns.kept.Missing)
--                                      ^ diag: undefined-field
--                                                       ^ diag: undefined-field
kept:GetModule("EmbeddedKeptModule"):OwnOfModule()

-- One made of a table that is already there has more than the scan sees written on it.
AceAddon:GetAddon("EmbeddedFromNew"):Own()
print(AceAddon:GetAddon("EmbeddedFromNew").Missing, AceAddon:GetAddon("EmbeddedFromTable").Before)
--                                         ^ diag: undefined-field

-- The addon's namespace is the object made of it.
local made = AceAddon:GetAddon("EmbeddedNamespace")
made:Own()
made:OnNamespace()
made:RegisterEvent("PLAYER_LOGIN")
made:RegisterEvent("PLAYER_LOGOUT")
--                 ^ diag: type-mismatch
print(made.value, made.Missing)
--                     ^ diag: undefined-field
ns:Own()
ns:RegisterEvent("PLAYER_LOGIN")
