-- KOReader, loaded and waiting for a book. Loading takes most of the time a book needs to open,
-- so Revive runs this while its home screen shows, and later only writes the book's path into
-- the pipe (first argument). Runs in KOReader's folder, in place of koreader.sh; when anything is
-- unusual it ends, and Revive starts koreader.sh as before.
local pipe = arg[1]

-- koreader.sh installs a downloaded update.
local update = io.open("ota/koreader.updated.tar")
if update then os.exit(1) end

-- From koreader.sh: reader.lua compares this copy, and calibre answers on this port.
local calibre = "INPUT -i wlan0 -p udp --dport 8134 -j ACCEPT 2>/dev/null"
os.execute("cp -pf koreader.sh /var/tmp/koreader.sh 2>/dev/null; /usr/sbin/iptables -D " .. calibre)

require("setupkoenv")

-- The buttons belong to the home screen until there is a book: opening them is put off.
local real = require("libs/libkoreader-input")
local waiting, put_off = true, {}
package.loaded["libs/libkoreader-input"] = setmetatable({
    open = function(path)
        if not waiting then return real.open(path) end
        table.insert(put_off, function() require("device/input").opened_devices[path] = real.open(path) end)
        return -1
    end,
    fdopen = function(fd)
        if not waiting then return real.fdopen(fd) end
        table.insert(put_off, function() real.fdopen(fd) end)
    end,
    waitForEvent = function(...)
        -- KOReader has a question of its own (after an update): it cannot be asked here.
        if waiting then os.exit(1) end
        return real.waitForEvent(...)
    end,
}, { __index = real })

-- So does the screen: KOReader paints it white while it starts, behind the home screen's back.
-- Until there is a book it paints on plain memory at the same address instead.
local ffi = require("ffi")
require("ffi/posix_h")
local C = ffi.C
local MAP_PRIVATE, MAP_FIXED = 2, 16
local BB = require("ffi/blitbuffer")
local new = BB.new
function BB.new(w, h, kind, screen, stride, ...)
    if screen then
        BB.new = new
        local size = bit.band(stride * h + 4095, -4096)
        local rw = bit.bor(C.PROT_READ, C.PROT_WRITE)
        C.mmap(screen, size, rw, bit.bor(MAP_PRIVATE, MAP_FIXED, C.MAP_ANONYMOUS), -1, 0)
        table.insert(put_off, function()
            local fb = require("device").screen
            C.mmap(screen, size, rw, bit.bor(C.MAP_SHARED, MAP_FIXED), fb.fd, 0)
            fb:clear()
        end)
    end
    return new(w, h, kind, screen, stride, ...)
end

package.preload["apps/reader/readerui"] = function()
    local ReaderUI = dofile("frontend/apps/reader/readerui.lua")
    local show = ReaderUI.showReader
    ReaderUI.showReader = function(self)
        ReaderUI.showReader = show
        -- Whatever a first book would load.
        require("pluginloader"):loadPlugins()
        require("ffi/koptcontext")
        require("document/credocument"):engineInit()
        collectgarbage()
        collectgarbage()

        local f = io.open(pipe)
        local book = f and f:read("*l")
        if not book then os.exit(1) end
        f:close()
        arg[1] = book

        waiting = false
        for _, open in ipairs(put_off) do open() end
        -- Buttons pressed in the home screen meanwhile.
        while real.waitForEvent(0, 1000) do end
        os.execute("/usr/sbin/iptables -A " .. calibre .. " &")
        return show(self, book)
    end
    return ReaderUI
end

-- reader.lua wants a file that exists; showReader above replaces it.
arg = { [0] = "reader.lua", "reader.lua" }
dofile("reader.lua")
