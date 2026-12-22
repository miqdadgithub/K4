-- Kindle Companion. All actions are local and initiated from its menu.
-- Uses KOReader's own non-touch menus; no services, polling, or network calls.
local Device = require("device")
local InfoMessage = require("ui/widget/infomessage")
local UIManager = require("ui/uimanager")
local WidgetContainer = require("ui/widget/container/widgetcontainer")
local lfs = require("libs/libkoreader-lfs")
local util = require("util")

local Companion = WidgetContainer:extend{
    name = "kindlecompanion",
    is_doc_only = false,
    wallpaper_root = "/mnt/us/KindleCompanion/wallpapers",
    library_root = "/mnt/us/documents/Books",
    notes_directory = "/mnt/us/documents/Kindle Companion",
}

local prompts = {
    "Which sentence stayed with you, and why?",
    "What did this passage make you question?",
    "Describe the main idea in your own words, without looking back.",
    "What would you ask the author if you could?",
    "Which detail changed the way you see a character or an argument?",
    "Where does this idea connect with something you have lived?",
    "What is left unsaid in this scene or argument?",
    "What might a thoughtful reader disagree with here?",
    "Which image, phrase, or example would you keep in your notebook?",
    "How does this chapter change what came before it?",
    "What do you expect next, and what clues support that expectation?",
    "What small idea from today's reading could you carry into tomorrow?",
}

local book_extensions = {
    epub=true, pdf=true, mobi=true, azw=true, azw3=true, fb2=true,
    djvu=true, djv=true, cbz=true, cbr=true, txt=true, rtf=true,
    html=true, htm=true, md=true, doc=true, docx=true,
}

-- Revive (the home screen) starts KOReader with REVIVE_LAUNCHED=1, with a book to open or
-- without one for the library. Once the file browser has been shown, this session is in
-- library mode and behaves as usual.
local revive_book = os.getenv("REVIVE_LAUNCHED") == "1"

function Companion:init()
    self.ui.menu:registerToMainMenu(self)
    self:darkerText()
    self:fewerPlugins()
    if not self.ui.document then
        -- Given a book, KOReader shows its file browser only when it could not open it. Back to
        -- Revive then, which says so (exit code 3: no use in trying again).
        if revive_book and arg and arg[1] and lfs.attributes(arg[1], "mode") ~= "directory" then
            UIManager:nextTick(function() UIManager:quit(3) end)
        end
        revive_book = false
    elseif revive_book then
        -- Tells Revive that the book opened (else it says "Could not open this book").
        local opened = io.open("/tmp/revive/book-opened", "w")
        if opened then opened:close() end
        -- Leaving the book (Home key, file-browser icon, end-of-book action) closes the reader
        -- first, which saves the progress; then, instead of the file browser, KOReader quits
        -- (as its own Exit does) and Revive comes back.
        self.ui.showFileManager = function() UIManager:quit() end
    end
end

-- Darker book text: Font Weight +1 and Contrast 1.45 for EPUB-like books, Contrast 4 for PDFs
-- and DjVu (measured on the Kindle: about as black as an EPUB page). `pale` holds the values to raise: KOReader's own, and this plugin's first default.
local darker_text = {
    { key = "copt_font_base_weight", option = "font_base_weight", pale = { [0] = true }, dark = 1 },
    { key = "copt_font_gamma", option = "font_gamma", pale = { [15] = true }, dark = 25 },
    { key = "kopt_contrast", option = "contrast", pale = { [1] = true, [1.5] = true }, dark = 4 },
}

-- Raises the pale values in the defaults and in the open book, once each, so a value chosen
-- later is never changed. Plugins start before KOReader reads the book's own settings, so the
-- page is drawn darker at once. Not in onDocSettingsLoad: docsettingtweak ends that event.
function Companion:darkerText()
    local configurable = self.ui.document and self.ui.document.configurable
    if not G_reader_settings:isTrue("revive_darker_text") then
        for _, d in ipairs(darker_text) do
            local value = G_reader_settings:readSetting(d.key)
            if value == nil or d.pale[value] then
                G_reader_settings:saveSetting(d.key, d.dark)
                -- The open book has loaded its defaults already.
                if configurable and d.pale[configurable[d.option]] then
                    configurable[d.option] = d.dark
                end
            end
        end
        G_reader_settings:saveSetting("revive_darker_text", true)
    end
    local book = self.ui.document and self.ui.doc_settings
    if book and not book:isTrue("revive_darker_text") then
        for _, d in ipairs(darker_text) do
            if d.pale[book:readSetting(d.key)] then
                book:saveSetting(d.key, d.dark)
            end
        end
        book:saveSetting("revive_darker_text", true)
    end
end

-- KOReader reads every add-on before it shows a page. These need a touch screen, a light or a
-- real keyboard, or are tools for programmers. Switched off once, from the next book on;
-- whoever wants one ticks it again in KOReader's plugin list and it stays.
local not_for_this_kindle = {
    "autodim", "autowarmth", "autostandby", "externalkeyboard", "gestures", "hello",
    "httpinspector", "japanese", "keepalive", "newsdownloader", "perceptionexpander",
    "qrclipboard", "SSH", "systemstat", "terminal", "texteditor", "timesync", "wallabag",
}

function Companion:fewerPlugins()
    if G_reader_settings:isTrue("revive_fewer_plugins") then return end
    local off = G_reader_settings:readSetting("plugins_disabled") or {}
    for _, name in ipairs(not_for_this_kindle) do off[name] = true end
    G_reader_settings:saveSetting("plugins_disabled", off)
    G_reader_settings:saveSetting("revive_fewer_plugins", true)
end

function Companion:message(text)
    UIManager:show(InfoMessage:new{ text = text })
end

function Companion:canUseSleepScreens()
    return Device.supportsScreensaver and Device:supportsScreensaver()
end

function Companion:chooseTheme(folder)
    if not self:canUseSleepScreens() then
        self:message("Custom sleep screens are not available on this device's current setup.")
        return false
    end
    local path = self.wallpaper_root .. "/" .. folder
    if lfs.attributes(path, "mode") ~= "directory" then
        self:message("This collection has not been copied yet:\n\n" .. path)
        return false
    end
    G_reader_settings:saveSetting("screensaver_type", "random_image")
    G_reader_settings:saveSetting("screensaver_dir", path)
    G_reader_settings:saveSetting("screensaver_cycle_images_alphabetically", false)
    G_reader_settings:saveSetting("screensaver_cycle_index", 0)
    G_reader_settings:saveSetting("screensaver_show_message", false)
    G_reader_settings:saveSetting("screensaver_img_background", "white")
    G_reader_settings:saveSetting("screensaver_stretch_images", false)
    G_reader_settings:saveSetting("screensaver_rotate_auto_for_best_fit", false)
    self:message("Collection selected. An image is picked at random each time KOReader goes to sleep.\n\nThe Kindle is not woken to change the picture.")
    return true
end

function Companion:chooseSleepMode(mode)
    if not self:canUseSleepScreens() then
        self:message("Custom sleep screens are not available on this device's current setup.")
        return false
    end
    if mode == "readingprogress" and not self.ui.statistics then
        self:message("Enable KOReader's Reading statistics plugin to use this mode.")
        return false
    end
    if mode ~= "cover" and mode ~= "readingprogress" then return false end
    G_reader_settings:saveSetting("screensaver_type", mode)
    self:message("Sleep-screen mode selected. It will appear the next time KOReader sleeps.")
    return true
end

function Companion:notesPath()
    return self.notes_directory .. "/reading-notes.txt"
end

function Companion:appendNote(text)
    text = (text or ""):match("^%s*(.-)%s*$")
    if text == "" then return nil, "Write a note before saving." end
    local ok, err = util.makePath(self.notes_directory)
    if not ok then return nil, "Could not create the notebook folder: " .. tostring(err) end
    local file, open_err = io.open(self:notesPath(), "ab")
    if not file then return nil, "Could not open the notebook: " .. tostring(open_err) end
    local context = ""
    if self.ui.document and self.ui.document.file then
        context = "\nBook: " .. (self.ui.document.file:match("([^/]+)$") or self.ui.document.file)
    end
    local written, write_err = file:write("\n--- " .. os.date("%Y-%m-%d %H:%M") .. " ---" .. context .. "\n" .. text .. "\n")
    local closed, close_err = file:close()
    if not written or not closed then
        return nil, "Could not finish saving the note: " .. tostring(write_err or close_err)
    end
    return true
end

function Companion:newNote()
    local InputDialog = require("ui/widget/inputdialog")
    local dialog
    dialog = InputDialog:new{
        title = "New reading note",
        input = "",
        input_hint = "A thought, quote, or question to keep",
        allow_newline = true,
        buttons = {{
            { text = "Cancel", id = "close", callback = function() UIManager:close(dialog) end },
            { text = "Save", callback = function()
                local ok, err = self:appendNote(dialog:getInputText())
                if ok then
                    UIManager:close(dialog)
                    self:message("Note saved. Your notebook is a plain-text file in documents/Kindle Companion.")
                else
                    self:message(err)
                end
            end },
        }},
    }
    UIManager:show(dialog)
    dialog:onShowKeyboard()
end

function Companion:readNotebook()
    local file = io.open(self:notesPath(), "rb")
    if not file then
        self:message("Your notebook is empty. Choose New reading note to begin.")
        return
    end
    -- Keep the viewer light on a Kindle 4. All older notes remain in the file.
    local size = file:seek("end") or 0
    local start = math.max(0, size - 65536)
    file:seek("set", start)
    local text = file:read("*a") or ""
    file:close()
    if start > 0 then
        text = "[Showing the latest notes. The complete notebook is saved on your Kindle.]\n\n"
            .. (text:match("\n(.*)") or text)
    end
    local TextViewer = require("ui/widget/textviewer")
    UIManager:show(TextViewer:new{
        title = "Reading notebook",
        text = text,
        text_type = "file_content",
    })
end

function Companion:reflectionPrompt()
    self:message(prompts[math.random(#prompts)] .. "\n\nUse New reading note if you want to keep your answer.")
end

function Companion:bookRoulette()
    if lfs.attributes(self.library_root, "mode") ~= "directory" then
        self:message("The Books folder was not found:\n\n" .. self.library_root)
        return
    end
    local DocumentRegistry = require("document/documentregistry")
    local chosen, count = nil, 0
    -- Reservoir sampling keeps memory use constant while scanning the library.
    util.findFiles(self.library_root, function(path, name)
        local extension = name:match("%.([^%.]+)$")
        if extension and book_extensions[extension:lower()] and DocumentRegistry:hasProvider(path) then
            count = count + 1
            if math.random(count) == 1 then chosen = path end
        end
    end, true)
    if not chosen then
        self:message("No readable books were found in documents/Books.")
        return
    end
    local ConfirmBox = require("ui/widget/confirmbox")
    UIManager:show(ConfirmBox:new{
        text = "Try this book?\n\n" .. (chosen:match("([^/]+)$") or chosen),
        ok_text = "Open book",
        ok_callback = function()
            require("apps/reader/readerui"):showReader(chosen)
        end,
    })
end

function Companion:componentAction(component, method)
    local module = self.ui[component]
    if module and type(module[method]) == "function" then
        return module[method](module)
    end
    self:message("This tool is unavailable here. Check KOReader's plugin settings and reopen the reader.")
end

function Companion:shortcuts()
    local TextViewer = require("ui/widget/textviewer")
    UIManager:show(TextViewer:new{
        title = "Kindle 4 reading shortcuts",
        text = "Menu: top menu\nCenter press: bottom menu\nBack: close a dialog\n\nHold ScreenKB (keyboard key), then:\nUp: table of contents\nRight: add bookmark\nLeft: bookmarks, notes and highlights\nDown: book map\nBack: previous book\nHome: toggle Wi-Fi\nMenu: screenshot\n\nLeave Wi-Fi off for offline reading. The sleep-screen picture changes on each sleep, not on a timer.\n\nNotebook location:\ndocuments/Kindle Companion/reading-notes.txt\n\nKindle Companion works offline. It does not send your books or notes anywhere.",
    })
end

function Companion:addToMainMenu(menu_items)
    local themes = {}
    for _, theme in ipairs({
        { "mix", "Mixed collection" },
        { "anime", "Anime collection" },
        { "cute", "Cute collection" },
        { "classic", "Classic art collection" },
    }) do
        local folder, title = theme[1], theme[2]
        themes[#themes + 1] = {
            text = title,
            radio = true,
            enabled_func = function()
                return self:canUseSleepScreens()
                    and lfs.attributes(self.wallpaper_root .. "/" .. folder, "mode") == "directory"
            end,
            checked_func = function()
                return G_reader_settings:readSetting("screensaver_type") == "random_image"
                    and G_reader_settings:readSetting("screensaver_dir") == self.wallpaper_root .. "/" .. folder
            end,
            callback = function() self:chooseTheme(folder) end,
        }
    end
    themes[#themes + 1] = {
        text = "Shuffle images",
        enabled_func = function() return self:canUseSleepScreens() end,
        checked_func = function()
            return not G_reader_settings:isTrue("screensaver_cycle_images_alphabetically")
        end,
        callback = function()
            local in_order = not G_reader_settings:isTrue("screensaver_cycle_images_alphabetically")
            G_reader_settings:saveSetting("screensaver_cycle_images_alphabetically", in_order)
            G_reader_settings:saveSetting("screensaver_cycle_index", 0)
            self:message(in_order and "Images will cycle in order, one per sleep."
                or "An image will be picked at random each sleep.")
        end,
    }
    themes[#themes + 1] = {
        text = "Current book cover",
        enabled_func = function() return self:canUseSleepScreens() end,
        callback = function() self:chooseSleepMode("cover") end,
    }
    themes[#themes + 1] = {
        text = "Reading progress",
        enabled_func = function() return self:canUseSleepScreens() and self.ui.statistics ~= nil end,
        callback = function() self:chooseSleepMode("readingprogress") end,
    }
    local tools = {}
    for _, action in ipairs({
        { "Read timer", "readtimer", "onShowTimer" },
        { "Reading progress", "statistics", "onShowReaderProgress" },
        { "Reading calendar", "statistics", "onShowCalendarView" },
        { "Vocabulary review", "vocabulary_builder", "onShowVocabBuilder" },
    }) do
        local title, component, method = action[1], action[2], action[3]
        tools[#tools + 1] = {
            text = title,
            enabled_func = function()
                local module = self.ui[component]
                return module ~= nil and type(module[method]) == "function"
            end,
            callback = function() self:componentAction(component, method) end,
        }
    end
    menu_items.kindlecompanion = {
        text = "Kindle Companion",
        sorting_hint = "more_tools",
        sub_item_table = {
            { text = "Sleep-screen collection", sub_item_table = themes },
            { text = "New reading note", callback = function() self:newNote() end },
            { text = "Read my notebook", callback = function() self:readNotebook() end },
            { text = "Pick a book for me", callback = function() self:bookRoulette() end },
            { text = "Reflection prompt", callback = function() self:reflectionPrompt() end },
            { text = "Reading tools", sub_item_table = tools },
            { text = "Button shortcuts & help", callback = function() self:shortcuts() end },
        },
    }
end

return Companion
