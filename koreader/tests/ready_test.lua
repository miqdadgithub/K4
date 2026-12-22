-- Checks ready.lua with a pretend KOReader folder: buttons and screen are left alone until the book's path comes through the pipe.
-- Run from the repository root: luajit koreader/tests/ready_test.lua
local script = io.popen("pwd"):read("*l") .. "/koreader/plugins/kindlecompanion.koplugin/ready.lua"
local dir = os.tmpname()
os.remove(dir)

local function write(name, text)
    local f = assert(io.open(dir .. "/" .. name, "w"))
    f:write(text)
    f:close()
end

os.execute("mkdir -p '" .. dir .. "/libs' '" .. dir .. "/ffi' '" .. dir .. "/frontend/apps/reader' '" .. dir .. "/ota'")
write("setupkoenv.lua", "")
write("libs/libkoreader-input.lua", [[
local left = 2
return {
    open = function(path) print("open " .. path) return 7 end,
    fdopen = function(fd) print("fdopen " .. fd) end,
    waitForEvent = function() left = left - 1 print("event") return left > 0 end,
}]])
write("ffi/posix_h.lua", [[
require("ffi").cdef("void *mmap(void *, size_t, int, int, int, long); int open(const char *, int); " ..
    "enum { PROT_READ = 1, PROT_WRITE = 2, MAP_SHARED = 1, MAP_ANONYMOUS = 32 };")]])
write("ffi/blitbuffer.lua", "return { new = function(w, h, kind, data) return data end }")
write("stubs.lua", [[
-- The screen is a file; like KOReader, starting paints it white (here: W).
local ffi = require("ffi")
local size, screen = 800 * 600, { fd = ffi.C.open("screen", 2) }
screen.data = require("ffi/blitbuffer").new(600, 800, 8, ffi.cast("char *", ffi.C.mmap(nil, size, 3, 1, screen.fd, 0)), 600, 600)
function screen:clear() ffi.fill(self.data, size, 87) end
function seen(when) local f = io.open("screen") print(when .. ": " .. f:read(5)) f:close() end
screen:clear()
package.preload["device"] = function() return { screen = screen } end
package.preload["device/input"] = function() return { opened_devices = {} } end
package.preload["pluginloader"] = function() return { loadPlugins = function() print("plugins") end } end
package.preload["ffi/koptcontext"] = function() return {} end
package.preload["document/credocument"] = function() return { engineInit = function() print("fonts") seen("waiting") end } end]])
write("screen", ("home "):rep(800 * 600 / 5))
write("frontend/apps/reader/readerui.lua", [[
return { showReader = function(self, book) seen("book") print("show " .. book) end }]])
write("reader.lua", [[
dofile("stubs.lua")
local input = require("libs/libkoreader-input")
input.fdopen(4)
input.open("fake_events")
if QUESTION then input.waitForEvent() end
local ReaderUI = require("apps/reader/readerui")
ReaderUI:showReader(arg[1])
print("fd " .. require("device/input").opened_devices.fake_events)
ReaderUI:showReader("second.epub")]])

-- `book`: also writes a book's path into the pipe.
local function run(book, before)
    local writer = book and "(timeout 5 sh -c \"echo 'A book.pdf' > pipe\" > /dev/null 2>&1 &); " or ""
    local p = io.popen("cd '" .. dir .. "' && rm -f pipe && mkfifo pipe && " .. writer .. "timeout 5 luajit "
        .. (before or "") .. " '" .. script .. "' pipe 2>&1; echo exit $?")
    local out = p:read("*a")
    p:close()
    return out
end

local failed = false
local function check(name, got, want)
    if got ~= want then
        failed = true
        print("FAIL " .. name .. "\n--- got\n" .. got .. "--- want\n" .. want)
    else
        print("ok   " .. name)
    end
end

check("the book is shown, and the buttons and the screen open just before", run(true),
    "plugins\nfonts\nwaiting: home \nfdopen 4\nopen fake_events\nevent\nevent\nbook: WWWWW\nshow A book.pdf\nfd 7\nbook: WWWWW\nshow second.epub\nexit 0\n")
check("a question before the book ends it", run(false, [[-e "QUESTION=true"]]), "exit 1\n")
write("ota/koreader.updated.tar", "")
check("a waiting update is left to koreader.sh", run(false), "exit 1\n")
os.execute("rm -rf '" .. dir .. "'")
os.exit(failed and 1 or 0)
