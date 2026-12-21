---@meta _
--- Override: Ketho types Blizzard's `FileAsset` as a path alone; the client takes a
--- file ID as well (`Cooldown:SetSwipeTexture(136235)`).

---@alias FileAsset fileID|string
