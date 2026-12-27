on run argv
    if application "Ghostty" is not running then return ""
    set resultText to ""
    tell application "Ghostty"
        with timeout of 8 seconds
            repeat with surface in terminals
                try
                    set cwd to working directory of surface
                    repeat with i from 1 to (count of argv)
                        considering case
                            if cwd is (item i of argv) then
                                set resultText to resultText & (i as text) & " " & ((id of surface) as text) & linefeed
                                exit repeat
                            end if
                        end considering
                    end repeat
                end try
            end repeat
        end timeout
    end tell
    return resultText
end run
