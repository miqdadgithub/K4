-- Draws page 1 of the PDF $REVIVE_BOOK in grey, as large as fits $REVIVE_W x $REVIVE_H, and
-- writes it to stdout as a PGM. Run by covers.rs with KOReader's luajit in KOReader's folder.
require("setupkoenv")
local ffi = require("ffi")
local mupdf = require("ffi/mupdf")
local DrawContext = require("ffi/drawcontext")
mupdf.cache_size = 8 * 1024 * 1024
local doc = mupdf.openDocument(os.getenv("REVIVE_BOOK"))
if doc:needsPassword() then error("password needed") end
doc:setColorRendering(false)
local page = doc:openPage(1)
local dc = DrawContext.new()
local w, h = page:getSize(dc)
dc:setZoom(math.min(os.getenv("REVIVE_W") / w, os.getenv("REVIVE_H") / h))
w, h = page:getSize(dc)
w, h = math.max(1, math.floor(w)), math.max(1, math.floor(h))
local bb = page:draw_new(dc, w, h, 0, 0)
io.write("P5\n", w, " ", h, "\n255\n")
for y = 0, h - 1 do
    io.write(ffi.string(ffi.cast("char *", bb.data) + y * tonumber(bb.stride), w))
end
