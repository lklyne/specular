#!/bin/sh
# Says why a window run cannot be watched on this machine and exits 1, or
# exits 0 and says nothing. `run.sh --kit` asks before it starts. A window
# run needs macOS, a login session on the display, and a screen that is not
# locked: a locked screen draws nothing and its pointer steps land nowhere.
#
# The lock is read from the session's CGSSessionScreenIsLocked, which macOS
# sets only while the screen is locked. A macOS that stops setting it makes
# a locked screen look unlocked here.
[ "$(uname)" = Darwin ] || { echo "not macOS"; exit 1; }
session=$(osascript -l JavaScript -e '
ObjC.import("CoreGraphics");
ObjC.bindFunction("CGSessionCopyCurrentDictionary", ["id", []]);
JSON.stringify(ObjC.deepUnwrap($.CGSessionCopyCurrentDictionary()))' 2>/dev/null)
case $session in
    *'"kCGSSessionOnConsoleKey":true'*) ;;
    *) echo "no login session on the display"; exit 1 ;;
esac
case $session in
    *'"CGSSessionScreenIsLocked":true'* | *'"CGSSessionScreenIsLocked":1'*)
        echo "the screen is locked"; exit 1 ;;
esac
exit 0
