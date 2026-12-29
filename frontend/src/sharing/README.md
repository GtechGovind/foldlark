# frontend/src/sharing

The Share panel: what is sent, devices nearby, the QR code for a phone, and requests from others.

The app has one `Sharing` for all windows, because others see this PC once. One window at a time shows the panel. It
opens by itself only for a request, and never takes the keyboard then.

After a transfer with a PC that has this app too, a line below it offers "Remember" (`rows.rs`, `flow.rs`). The engine
then keeps the key. A PC that is known again is first in the list, marked "Remembered device", and its request shows
no code. A request of a known PC with "Save its files without asking" on is accepted at once, and the panel shows it
(`mod.rs`). The switch and "Forget" are in `frontend/src/settings/network.rs`. In a private window, and in a copy that
runs from a folder, every device is a stranger.

After "can_go_on", "Try again" sends the same files to the same device, also when it came back under another number.
