# plugins/shell-host

Runs code of other installed programs, so that it never runs inside the app. The program is `foldlark-shell-host`.

What it does now:

- Lists what other programs add to the right-click menu of files and folders, and carries out the chosen entry.
- Lists the places of Windows' "Send to" folder and sends files there.

It starts with the first right-click on a file or folder, and ends itself after a minute without a question.
Programs that were started from a menu keep running.

Each add-on runs on a thread of its own with a message loop, all at the same time. After two seconds without an answer
an add-on is left out, and the settings name it. When one crashes, only this program ends. The app then asks again, one
add-on at a time, finds the one that did it and turns it off.

It may read the list of installed add-ons in the registry, never write there. It touches files only when the user
chose an entry or a place.

May use: plugins/api, core, system, index.
Must never use: frontend, engine, another plugin.
