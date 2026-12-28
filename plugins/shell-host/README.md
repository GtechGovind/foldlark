# plugins/shell-host

Runs code of other installed programs, so that it never runs inside the app. The program is `undofold-shell-host`.

What it does now:

- Lists what other programs add to the right-click menu of files and folders, and carries out the chosen
  entry. That includes the commands of modern apps, which stand in the manifests of installed packages.
- Marks the entries of the cloud service that keeps the files in step, such as its share link and older versions. An
  add-on is the service's own when its file lies with the program of the service.
- Lists the places of Windows' "Send to" folder and sends files there, or to a program they were dropped on.
- Lists what other programs add after a drag with the right button.
- Reads icons, small pictures and badges that other programs have for the files on screen.
- Lets preview programs of other apps, such as Office, draw a file in a window that is on no screen, and sends the
  picture. Those programs run in processes of their own and get the file for reading only.
- Runs verbs such as Print, and shows Windows' own properties, because both load parts of other programs.

It starts with the first right-click on a file or folder, and a second one with the first folder that is shown, so that
a crash while reading a file closes no menu. Each ends itself after a minute without a question.
Programs that were started from a menu keep running.

Each add-on runs on a thread of its own with a message loop, all at the same time. After two seconds without an answer
an add-on is left out, and the settings name it. When one crashes, only this program ends. The app then asks again, one
add-on at a time, finds the one that did it and turns it off. A file whose picture made it crash keeps its plain icon
and is not tried again.

It may read the list of installed add-ons in the registry, never write there, and the
manifests of installed packages. Add-ons that an administrator blocked are left out. It touches files only when the user
chose an entry or a place.

May use: plugins/api, core, system, index.
Must never use: frontend, engine, another plugin.
