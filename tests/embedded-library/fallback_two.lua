-- Another library in a local of the same name, declared before the call too.
local Codec, oldMinor
Codec, oldMinor = LibStub:NewLibrary("EmbeddedCodecTwo-1.0", 1)
if not Codec then return end

function Codec:OnlyOther() return oldMinor end
--             ^ hover: (method) function EmbeddedCodecTwo-1.0:OnlyOther()
