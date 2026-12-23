local Glow = LibStub:GetLibrary("EmbeddedGlow-1.0")
--    ^ hover: (local) Glow: EmbeddedGlow-1.0 {
print(Glow.Start(UIParent, 1))
--         ^ def: external
local Optional = LibStub("EmbeddedGlow-1.0", true)
print(Optional and Optional:Stop(UIParent), Glow.Missing)
--                                               ^ diag: undefined-field
