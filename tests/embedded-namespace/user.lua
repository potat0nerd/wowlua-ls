-- The global's name reads as the addon's class, which lacks what the namespace has.
print(EmbeddedHub:OnNamespace(), EmbeddedHub.value)
local addon = LibStub("AceAddon-3.0"):GetAddon("EmbeddedHub")
--    ^ hover: (local) addon: EmbeddedHub
addon:Own()
