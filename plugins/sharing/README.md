# plugins/sharing

Sends files to phones and PCs nearby, and receives them. Nothing has to be installed on the other device. The program
is `undofold-sharing.exe`.

It starts when the user opens the Share panel, or with the first window when "Always receive" is on. It ends by itself
after a minute without work. The app asks it through `backend/engine`; the questions and answers are in
`plugins/api/src/sharing.rs`.

| Other device | Way | Encrypted |
|---|---|---|
| Android | Quick Share over the same Wi-Fi (`src/quick`) | yes, between the two devices |
| Any phone with a browser | a page behind a QR code (`src/page`) | no, see below |
| PC with this app | the same as Android, with fields of its own (`src/quick/known.rs`) | yes, between the two PCs |
| Windows PC without it | the sharing built into Windows, which the app opens (`backend/system/src/network`) | by Windows |

Two PCs with this app can also remember each other, and go on with a file after a lost connection. A phone gets
neither: it never sees the fields for it.

Inside `src`:

- `quick`: Android's Quick Share, both ways. `known.rs` knows a remembered PC again.
- `page`: the page for a phone's browser, its small web server and the QR code.
- `network`: this PC's address, finding devices and being found.
- `files`: reading what is sent, saving what comes in, and zip files. `kept.rs` notes the files of a lost connection.
- `crypto`: the cryptography of Windows (BCrypt), in the few forms that Quick Share needs.

## What it may touch

It reads the files the user sends and writes only new files into Downloads. The one file it writes on to is a
`.part` file of its own, after a lost connection. In the folder of the app it keeps `sharing.json`. It listens on one
address of the local network, and only while the panel is open, a page is open, or receiving is on. It never uses the
internet, never changes the firewall, and starts no other program. It never reads Windows' Credential Manager: the
app gives it the keys of remembered PCs with each question.

## Safety

Everything from the network is untrusted, and limited in size and time. A crash here does not reach the app.

- Nothing is saved before the user accepts, who sees who, what and how big. Both screens show the same code. The app
  accepts by itself only for a remembered PC with "Save its files without asking" on, after that PC proved its key.
- Names are cleaned (`backend/core/src/operations/received.rs`). Nothing is overwritten.
- A file gets its name only when it is whole. Until then it ends with `.part`, and Windows removes it as soon as the
  connection or the program ends. It is marked as coming from outside, so that Windows warns before running it.
- One case leaves the `.part` file there: the connection to a PC with this app was lost, after the user's yes. See
  "After a lost connection" below.
- The address of the page has a secret of 128 bits. The first phone that opens it uses it up, everybody else is refused,
  and the page closes after 10 minutes.
- The page is plain HTTP, because no browser trusts a certificate for a PC at home. Somebody who can listen to the Wi-Fi
  could read the files. The panel says so. Quick Share has no such gap.

## Remembered PCs

Only two PCs with this app can remember each other (`src/quick/known.rs`). A phone cannot, because Quick Share gives
no proof of who it is without a Google account.

- The handshake gives both sides a secret that nobody else has. Two keys of our own are made from it: one for the
  pair, and one that is different for every connection.
- When both users press "Remember", each app keeps the key of the pair, and which of the two it was, in Windows'
  Credential Manager (`backend/engine/src/sharing.rs`). This program gets the keys with each question and stores none.
  At most 24 are known.
- The next time, each side sends 24 proofs of 16 bytes inside the encrypted connection, in a field that Quick Share
  does not know. A proof is made with the key of the pair from the key of this connection, the side that speaks
  and which of the two PCs it is. So it cannot be used in another connection, or sent back, and a PC that somebody
  leads to itself does not take itself for the other one. Places without a known PC hold random bytes.
- The one who sends speaks first, and only to a device whose announcement has our text. The other side answers only
  then. A phone never gets these fields.
- On the network the PC shows a text `u` with 24 tags of 7 bytes, beside the name. A tag is made with the key of a
  pair from what the PC says about itself, which has 16 new random bytes each time the PC becomes visible. Places
  without a known PC hold random bytes. So the text has the same length for everybody and is new each time. It says
  that this app is there, and not who is known or how many.
- A tag only says where to look. Somebody could copy it together with the announcement. Before anything is sent to a
  device that the list shows as known, it must give the proof, or the transfer ends with `handshake_failed`.

## After a lost connection

- **Two PCs with this app** (`src/files/kept.rs`, `src/desk.rs`). The sender names each file with a token of 16 bytes,
  made with a key of its own from the path, the size and the date of the file. A folder has none, because its zip
  file cannot start in the middle. When the connection is lost after the yes, the receiver leaves what has arrived:
  whole files under their names, and the rest as `.part`, cut to what is on the disk. It notes token, path and size
  in `sharing.json` and says `can_go_on`. When the same files come again, it answers how much of each it has, and the
  sender goes on from there. A part whose size is not as noted is not used.
- An entry goes when all files have arrived, when the next try ends in another way than a lost connection, or after
  7 days, the next time `Nearby` starts. With more than 5,000 the oldest go. Its `.part` file is removed with it,
  unless its size has changed. Whole files are never removed.
- When the same files come while the old connection still looks alive, the old one ends first.
- The token also depends on who gets the file. So another PC that got the same file cannot go on with it, or ask about
  it. The sender looks again at the end of a file whether it is still the same, and otherwise stops.
- A private window and a copy that runs from a folder know nobody, show no text `u`, and look like any other device
  with Quick Share. So nothing is noted, and nothing goes on.
- **A phone's browser that sends** (`src/page/take.rs`, `page.js`). The page asks how much of the file has arrived and
  sends the rest, with the header `Upload-Offset`. It tries for a minute, and the PC waits as long. Then the
  unfinished file is removed.
- **A phone's browser that takes** a file can ask for the rest of it. A zip file cannot start in the middle.
- **Quick Share with a phone** starts again, and the unfinished file is removed.

## Sources

- Quick Share: Google's Nearby Connections, <https://github.com/google/nearby>, Apache License 2.0. Only the format of
  the messages is used. The files that follow it name it.
- Finding Windows PCs: Microsoft's published protocol [MS-CDP].

May use: plugins/api, core, system, index.
Must never use: frontend, engine, another plugin.
