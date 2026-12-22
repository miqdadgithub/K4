-- Checks the darker book text of kindlecompanion.koplugin without KOReader.
-- Run from the repository root: luajit koreader/tests/kindlecompanion_test.lua
local function stub(name, value) package.preload[name] = function() return value end end
stub("device", {})
stub("ui/widget/infomessage", {})
local quit_code
stub("ui/uimanager", { quit = function(_, code) quit_code = code or 0 end, nextTick = function(_, f) f() end })
stub("libs/libkoreader-lfs", { attributes = function(path) return path:sub(-1) == "/" and "directory" or "file" end })
stub("util", {})
stub("ui/widget/container/widgetcontainer", {
    extend = function(_, class) class.__index = class; return class end,
})

local function settings(data)
    return {
        data = data,
        readSetting = function(self, key) return self.data[key] end,
        saveSetting = function(self, key, value) self.data[key] = value end,
        isTrue = function(self, key) return self.data[key] == true end,
    }
end

local launched
local getenv = os.getenv
function os.getenv(name) if name == "REVIVE_LAUNCHED" then return launched end return getenv(name) end
local Companion = dofile("koreader/plugins/kindlecompanion.koplugin/main.lua")

-- Opens a book the way ReaderUI does: the defaults are loaded, the plugins start, and only
-- then the values saved with the book are read. No DocSettingsLoad event: another plugin
-- (docsettingtweak) handles it first and ends it.
local function open(defaults, book)
    G_reader_settings = settings(defaults)
    local options = {
        font_base_weight = defaults.copt_font_base_weight or 0,
        font_gamma = defaults.copt_font_gamma or 15,
        contrast = defaults.kopt_contrast or 1,
    }
    local ui = {
        menu = { registerToMainMenu = function() end },
        document = { configurable = options },
        doc_settings = settings(book),
    }
    setmetatable({ ui = ui }, Companion):init()
    for option, key in pairs({ font_base_weight = "copt_font_base_weight", font_gamma = "copt_font_gamma", contrast = "kopt_contrast" }) do
        if book[key] ~= nil then options[option] = book[key] end
    end
    return options
end

local function check(what, got, weight, gamma, contrast)
    local text = string.format("%s: weight %s, gamma %s, contrast %s", what, got.font_base_weight, got.font_gamma, got.contrast)
    assert(got.font_base_weight == weight and got.font_gamma == gamma and got.contrast == contrast, text)
end

check("a new book", open({}, {}), 1, 25, 4)

-- Books opened before keep KOReader's pale values in their own settings.
local defaults = {}
local book = { copt_font_base_weight = 0, copt_font_gamma = 15, kopt_contrast = 1 }
check("a book opened before", open(defaults, book), 1, 25, 4)

-- A value chosen afterwards is the owner's: it stays, for the book and as the default.
book.kopt_contrast, book.copt_font_base_weight = 1, 0
check("the owner's choice for a book", open(defaults, book), 0, 25, 1)
defaults.kopt_contrast = 1
check("the owner's default", open(defaults, {}), 1, 25, 1)

-- 1.5 was this plugin's first default, so it is raised too; other values are the owner's.
defaults = { copt_font_base_weight = 1, kopt_contrast = 1.5 }
check("the earlier default", open(defaults, {}), 1, 25, 4)
check("a book saved with it", open(defaults, { kopt_contrast = 1.5 }), 1, 25, 4)
check("values already chosen", open({}, { copt_font_base_weight = 3, copt_font_gamma = 36, kopt_contrast = 0.8 }), 3, 36, 0.8)

-- Add-ons this Kindle cannot use go off once; the owner's own choices stay.
defaults = { plugins_disabled = { statistics = true } }
open(defaults, {})
assert(defaults.plugins_disabled.terminal and defaults.plugins_disabled.statistics, "off, next to the owner's own")
assert(not defaults.plugins_disabled.coverbrowser and not defaults.plugins_disabled.autosuspend, "needed ones stay")
defaults.plugins_disabled.terminal = nil
open(defaults, {})
assert(not defaults.plugins_disabled.terminal, "one switched on again stays on")

-- The library has no book.
G_reader_settings = settings({})
setmetatable({ ui = { menu = { registerToMainMenu = function() end } } }, Companion):init()

-- The file browser instead of the book: KOReader ends with 3. Not when Revive asked for the
-- library, nor when KOReader was started from elsewhere.
local function browser(from_revive, path)
    launched, quit_code, arg = from_revive, nil, { path }
    local plugin = dofile("koreader/plugins/kindlecompanion.koplugin/main.lua")
    setmetatable({ ui = { menu = { registerToMainMenu = function() end } } }, plugin):init()
    return quit_code
end
assert(browser("1", "/mnt/us/documents/broken.pdf") == 3)
assert(browser("1", nil) == nil and browser("1", "/mnt/us/documents/") == nil)
assert(browser(nil, "/mnt/us/documents/broken.pdf") == nil)

print("kindlecompanion: ok")
