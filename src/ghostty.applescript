on run argv
    set {workDir, runCmd, wantedID, openMode, taskTitle} to argv
    tell application "Ghostty"
        with timeout of 12 seconds
            if wantedID is not "" or openMode is "locate" then
                repeat with surface in terminals
                    set tid to (id of surface) as text
                    if wantedID is not "" and tid is wantedID then
                        considering case
                            if runCmd is not "" or (working directory of surface) is workDir then
                                focus surface
                                activate
                                return tid
                            end if
                        end considering
                    end if
                end repeat
                if openMode is "locate" then return ""
            end if
            set cfg to new surface configuration
            set initial working directory of cfg to workDir
            if runCmd is not "" then set command of cfg to runCmd
            if openMode is "tab" and (count of windows) > 0 then
                set newTab to new tab in (front window) with configuration cfg
            else
                set newWindow to new window with configuration cfg
                set newTab to selected tab of newWindow
            end if
            set newTerminal to terminal 1 of newTab
            if taskTitle is not "" then
                try
                    set name override of newTerminal to taskTitle
                end try
            end if
            activate
            return (id of newTerminal) as text
        end timeout
    end tell
end run
