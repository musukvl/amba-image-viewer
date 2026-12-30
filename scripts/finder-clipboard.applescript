on run argv
    set actionName to item 1 of argv
    set testFolder to (POSIX file (item 2 of argv)) as alias
    tell application "Finder"
        if actionName is "open" then
            activate
            set testWindow to make new Finder window to testFolder
            return (id of testWindow) as text
        end if
        set windowID to (item 3 of argv) as integer
        if actionName is "close" then
            if exists Finder window id windowID then close Finder window id windowID
            return
        end if
        repeat 50 times
            if frontmost and (id of front Finder window is windowID) then exit repeat
            delay 0.1
        end repeat
        if not frontmost or (id of front Finder window is not windowID) then error "Test window lost focus"
        if (target of front Finder window as alias) is not testFolder then error "Finder folder changed"
    end tell
    tell application "System Events"
        if actionName is "paste" then
            key code 9 using command down -- Command-V
        else if actionName is "copy" then
            key code 0 using command down -- Command-A
            delay 0.2
            key code 8 using command down -- Command-C
        end if
    end tell
end run
