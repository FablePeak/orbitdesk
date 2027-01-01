# Parity with the first interface

Every setting and action of the first, GPUI, interface (`src/gpui_ui/`, in the
history before it was removed), listed by where it was, to tick off as the nsh
interface gets it. A box is
ticked only when it works in the nsh app. Gaps that stay are named at the end.

## Home (`home.rs`)

- [x] Your ID, Copy ID, Change ID (6 to 16 letters, digits, - or _)
- [x] One-time password, copy it, make a new one
- [x] Status of this desktop: permanent password set (by you or the organization), another process shares it, incoming turned off, not logged in
- [ ] "Run with administrator rights"
- [x] Status line: ready, connecting, not ready and why
- [x] Connect by ID or IP: Connect, Transfer file, View only, TCP tunneling, Terminal, View camera (hidden ones follow the organization's flags)
- [x] Peer tabs: Recent sessions, Favorites, Discovered, Address book (hidden ones follow the flags)
- [x] Search by ID, name or user
- [x] View: the plate (instead of big tiles) or the list; sort: last used, remote ID, remote host, username
- [x] Online dots
- [x] Peer menu (secondary button on a row, or the "…" of the chosen computer's card): Connect, Transfer file, View only, TCP tunneling, Terminal, RDP, View camera, Rename, add to or remove from Favorites, Remove, Add to address book, Edit tags, Remove from address book, Forget password, Wake up
- [x] Address books: choose the book (own, shared with read, write or full control), read-only notice, add a computer (ID, name, password)
- [x] Tags: add, rename, delete, color (12 colors and the default), filter by tags, by intersection, untagged, unselect all
- [x] Discovered: scan the local network, empty text
- [ ] Update banner: version available, Update or Download, progress

## Settings (`home.rs`)

- [x] Managed by organization: notices, locked rows, Settings hidden, lock while someone controls this computer
- [x] Organization summary (server, signed by, what it sets)
- [x] PIN unlock of the security and network settings
- [x] General: theme (light, dark, system), language, open sessions in new windows, show displays in separate windows, ask for a session note
- [ ] General: start with the system (service: install, remove, state)
- [ ] General, recordings: record incoming sessions, open folder, show recordings
- [x] General, updates: version, check on startup
- [ ] General, updates: install automatically, check now
- [x] Security: accept incoming; accept by password, click or both; permanent password (set, remove)
- [x] Security: one-time password (off, length, numbers only, new now, lifetime in minutes)
- [x] Security: only allow while the window is open, close inactive sessions, PIN set or remove, IP whitelist, default connection password
- [ ] Security: Linux headless sign-in
- [x] Security: two-step verification (QR code, key, code), trusted devices (list, days left)
- [ ] Security: turn two-step verification off; remove a trusted device, or all of them
- [x] Security: permissions for incoming sessions (keyboard and mouse, clipboard, sound, file transfer, TCP tunnel, recording, privacy mode, block input, remote printer, remote restart)
- [x] Network: server, export, import from the clipboard, apply; direct IP access; discoverable on the local network; UDP hole punching
- [x] Network: direct access port, SOCKS5 or HTTP proxy
- [x] Display: codec
- [x] Display: default image quality (and custom), the host's limits
- [x] Account: logged in as, log out, log in
- [x] About: version, license, server, key fingerprint, credits
- [x] Language menu: "Default (system)" and 16 languages

## Sign in (login dialog in `home.rs`)

- [x] By email: address, code, send again after a while, another address, authenticator code next
- [x] By user name and password, with the two-step or emailed code
- [ ] By single sign-on: provider buttons, "continue in your browser" with the code, open again, copy link, cancel
- [ ] What the server offers decides what shows

## Session window (`remote.rs`)

- [x] Tabs of sessions; move a session to a new window
- [x] Connect states: connecting, password, disconnected, error
- [x] Connect states: waiting for the other person, remember the password, two-step code, trust this device, reconnect, key changed warning
- [ ] Connect states: sign in to a Linux computer
- [x] The remote screen: scale (original, shrink, stretch, custom %), scroll by mouse or scroll bars, pan
- [ ] Keyboard: map mode, translate mode (tests of what is sent only), Mac Command and Control, IME text
- [x] Mouse: left, right, middle, back, forward, wheel, swap buttons, reverse wheel, view only
- [ ] Remote cursor: show, zoom, follow; follow the remote window focus
- [x] Displays: choose
- [ ] Displays: one window each, resolution (and custom)
- [x] Custom image quality and frames per second, quality monitor
- [x] Codec, image quality presets, refresh
- [x] Keep on top, full screen
- [x] Send clipboard keystrokes
- [ ] Clipboard off, OS password, lock when the session ends
- [ ] Ctrl + Alt + Del, Lock, request elevation, block or unblock their input, privacy mode
- [x] Chat, note
- [ ] Screenshot, record, voice call, switch sides, restart remote device (waits and reconnects)
- [ ] File transfer and TCP tunneling from the toolbar
- [ ] Messages from the session (printed document, sound problems, recording saved, ...)

## Files (`files.rs`)

- [x] Local and remote panes: path, back, parent, refresh, show name, modified, size
- [x] New folder, delete (asks first), select, send, receive
- [x] Transfers list with progress and result

## Terminal, tunnels, recordings

- [x] Terminal window (`terminal.rs`)
- [x] Tunnels: local port, remote host, remote port, add, remove, open connections, RDP launch (`tunnels.rs`)
- [x] Recordings: list, play, export to AVI with progress (`recordings.rs`)

## Incoming (`cm.rs`)

- [x] Its own small window at the bottom right, opened when someone asks or is connected
- [x] Who asks and for what, Accept or Dismiss
- [x] Connected sessions: time, permissions that can be changed, chat and reply, disconnect
- [ ] Connected sessions: voice call (answer, decline, hang up), the privacy, blocked input and recording notices

## App (`mod.rs`, `tray.rs`, `brand.rs`, `ontop.rs`)

- [x] Tray: open, quit, tooltip with the ID, double click (left click on Linux); off with `ORBITDESK_NO_TRAY` or the `hide-tray` flag
- [x] Closing the window keeps the app in the tray while it can take sessions
- [x] Organization's branding: app name, accent color, logo
- [ ] "Switch sides" opens the session back
- [x] Theme follows the setting at once

## Gaps

These are notes of the port's first check, on one Windows computer. What they
call not tried was run before 0.2.0 on virtual machines with Windows Server
2022, Ubuntu 24.04 (X11) and macOS 26: two computers with each other, several
displays, clipboard, voice calls, privacy mode, blocked input, lock, restart,
elevation, the service, the printer, signing in through the browser, reduced
motion and the update from 0.1.2. What is still untried is in
[UNFINISHED.md](../../UNFINISHED.md).

Branding was looked at with a made-up organization written into the settings
file. The logo sits above the rail (the first interface showed it on Home),
and the tray keeps the app's own mark, as before.

"Switch sides" is written and covered by no test yet; it was not tried live
(on one computer it would have shown the desktop itself).

The update banner was looked at with a made-up newer version. 0.2.0 is the
first release that carries `latest.json`.

A ticked box was tried in the running app on Windows, or is pressed through by
a headless test (`screens/flows.rs`, `screens/session`), against a server that
is nowhere or only signs in. Every place was looked at in the running app in
light and dark, English and Vietnamese, at 1136×759 and 896×599. An unticked
box is written and compiles but was not tried that way; some need what this
computer does not give (an administrator, Linux, a released update, a camera,
an identity provider).

Shared books were tried against a server run on this computer: a read-only,
a read and write and a full control one, shared by another user. The read-only
one shows no add button and no editing commands; adding a computer with a
password and renaming a tag reached the server; a computer connected with the
password kept in its book, without asking.
Covered by tests but not tried live: filtering by intersection, unselecting all
tags, and a computer answering on the local network. Forget password, Wake up
and starting RDP from the peer menu were not tried.

The tray and the incoming window were tried on Windows: open and quit from the
tray menu, closing to the tray and back, `ORBITDESK_NO_TRAY` (the `hide-tray`
flag was not); a tunnel and a control request from a second copy, accepted,
dismissed and disconnected, a chat message received, and the window as tall as
its card, scrolling where the screen is too short (simulated). Not tried:
changing a permission, replying, voice calls and the privacy, blocked input and
recording notices, so that box stays open. The warning under a request says the
other person will see the screen whatever they ask for, as before.

The session window was tried on Windows between two copies on one computer,
over a direct connection: password, the picture, the toolbar, the display and
actions menus, the custom quality dialog, a chat message out, the quality
monitor, disconnecting and moving the mouse. Buttons, keys and the wheel on
the picture are covered by tests of what is sent, not tried live (on one
computer they would have driven the desktop itself).

The other sessions, the same way. Files: listing both sides, opening folders,
a new folder and its deletion on the other side, a file each way, and the
keyboard in a list. Terminal: the shell of a Windows host, typing Vietnamese,
colors, the cursor, history, scrolling back and the shell's end. Tunnels: a
forward that carries bytes both ways, the count of open connections, a port
forwarded twice and removing. Remote Desktop was not tried: it would open a
client onto this same computer. Everything else there is untried.

The deck of sessions (`screens/session/deck.rs`), with a file transfer and a
terminal or a view of the screen: choosing a card, the arrows, Enter and
Escape. Its motion was not watched, only where the cards end up.

Recordings, with a made-up recording: the list, the picture, play, pause, the
end, seeking with the mouse and the keyboard, and the export. The progress of
an export was not seen, the recording being too short; opening the folder was
not tried.

- Only a copy installed on Windows updates itself, with the silent setup
  program; the others open the release page. nsh's own file swap would remove
  the uninstaller and the files beside the program.
- Releases are not signed yet (`nsh.json` has no `updater.publicKey`), so a
  download is checked against the size and SHA-256 in `latest.json`, fetched
  over HTTPS.
- File transfers, terminals and tunnels stay in the main window, where each
  has its place; only a screen can have a window of its own. Moving a
  connected screen out from its menu was not tried in the running app.
- A terminal can't paste, as before.
- It needs macOS 14 or newer and Linux with GTK 4.14 or newer. The first
  interface ran on macOS 11 and on older Linux desktops.
- A change of view turns the new one in; the old one leaves at once instead
  of fading.
- The 3D scene appears about three seconds after Home first opens, once its
  shader has compiled; later visits show it at once.
- The middle, back and forward buttons click but can't be held
  (longbridge/nsh#9365, FablePeak/orbitdesk#1).
