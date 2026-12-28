# plugins/sharing

Sends files to phones and PCs near by, and receives them. Nothing has to be installed on the other device. The program
is `foldlark-sharing.exe`.

It starts when the user opens the Share panel, or with the first window when "Always receive" is on. It ends by itself
after a minute without work. The app asks it through `backend/engine`; the questions and answers are in
`plugins/api/src/sharing.rs`.

| Other device | Way | Encrypted |
|---|---|---|
| Android | Quick Share over the same Wi-Fi (`src/quick`) | yes, between the two devices |
| Any phone with a browser | a page behind a QR code (`src/page`) | no, see below |
| Windows PC | the sharing built into Windows, which the app opens (`backend/system/src/network`) | by Windows |

Inside `src`:

- `quick`: Android's Quick Share, both ways.
- `page`: the page for a phone's browser, its small web server and the QR code.
- `network`: this PC's address, finding devices and being found.
- `files`: reading what is sent, saving what comes in, and zip files.
- `crypto`: the cryptography of Windows (BCrypt), in the few forms that Quick Share needs.

## What it may touch

It reads the files the user sends and writes only new files into Downloads. It listens on one address of the local
network, and only while the panel is open, a page is open, or receiving is on. It never uses the internet, never changes
the firewall, and starts no other program.

## Safety

Everything from the network is untrusted, and limited in size and time. A crash here does not reach the app.

- Nothing is saved before the user accepts, who sees who, what and how big. Both screens show the same code.
- Names are cleaned (`backend/core/src/operations/received.rs`). Nothing is overwritten.
- A file gets its name only when it is whole. Until then Windows removes it as soon as the connection or the program
  ends. It is marked as coming from outside, so that Windows warns before running it.
- The address of the page has a secret of 128 bits. The first phone that opens it uses it up, everybody else is refused,
  and the page closes after 10 minutes.
- The page is plain HTTP, because no browser trusts a certificate for a PC at home. Somebody who can listen to the Wi-Fi
  could read the files. The panel says so. Quick Share has no such gap.

## Sources

- Quick Share: Google's Nearby Connections, <https://github.com/google/nearby>, Apache License 2.0. Only the format of
  the messages is used. The files that follow it name it.
- Finding Windows PCs: Microsoft's published protocol [MS-CDP].

May use: plugins/api, core, system, index.
Must never use: frontend, engine, another plugin.
