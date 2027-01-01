# Unfinished

What isn't done or tested yet. Kept current as work lands; see PLAN.md for the
full feature list and rounds.

## Not tested yet

- macOS and Linux with the 0.2.0 interface on real computers. Its functions were
  run there on virtual machines only (Ubuntu 24.04 with X11 and with GNOME
  on Wayland, macOS 15 and 26). It was
  tried by hand on Windows 10, with one display; docs/design/PARITY.md says
  which functions.
- Wayland on KDE and sway, and on a real screen anywhere. On GNOME 46, on a
  virtual machine without one, a session was tried: the portal's question, the
  picture, keys, mouse buttons and the wheel.
- "Follow remote cursor" and "follow remote window" under Wayland read
  XWayland, not the portal: on a scaled desktop they can pick the wrong
  display.
- Multiple monitors: tried with virtual displays on Linux and macOS, switching
  between them and adding, moving and taking one away. Not with real monitors,
  and on Windows with one display only.
- Quality presets (Fast, Balanced, Best): built, not tuned on a real network.
- Signing in or unlocking Windows by typing the password from the other side.
  Ctrl+Alt+Del through the service was tried on the desktop and on the lock
  screen of a virtual machine, whose sign-in screen then took no keys at all.
- Typing an administrator's password into Windows' own question for one. Saying
  yes and no to it was tried.
- Windows outside a virtual machine, for what only an administrator can do: the
  service, moving a copy for everyone, installing over ssh, with `/D=` and with
  the `.msi`, updating from 0.1.2, printing, and starting without Microsoft's C
  runtime and without Media Foundation. All of it was run on Windows Server 2022
  on GitHub's machines. The N editions were not tried.
- Voice and sound on real devices on Windows and macOS: those machines have
  none. Calls were asked for, answered and declined there, and their sound was
  checked on Linux.
- A real camera on any system: a made-up one was seen on Linux.
- A computer starting again after "Restart", with the service back by itself.
  Going down was seen on Windows and macOS; those machines don't come back.
- macOS 14, locking a Mac in a person's own signed-in session, and
  the keys inside a Mac's own session window (Command and Control, input
  methods).
- Two displays with different scales on Windows, and following the pointer or
  the window there. One display was tried at 100, 125, 150 and 175 %.
- Connections through real home routers, mobile networks and a slow relay far
  away. Hole punching was tried between virtual networks on one machine.
- Intune and SCCM themselves: the `.msi` was run as SYSTEM, as they do.
- `wss://` behind a Cloudflare tunnel. Behind nginx with its own certificate it
  was tried (`ORBITDESK_PUBLIC_URL`).

## Round 2, in progress

- [x] Clipboard sync (text), both ways
- [x] Chat (the person at the other computer replies from Home)
- [x] File transfer: browse both computers, send and get files and folders,
      new folder, delete, cancel
- [x] Direct LAN connections (by IP, port 21801, off by default), LAN
      discovery (Discovered tab), Wake-on-LAN
- [x] Accept / deny prompt on the host, and the password asked inside the
      session (3 tries)
- [x] Window rebuilt to match RustDesk's layout and colors, light and dark
- [x] Connection window on the host: accept, live permissions, chat,
      disconnect
- [x] Address book with tags, kept on this computer (`orbitdesk book` on the
      command line too). Sharing it through the server comes with accounts.
- [x] TCP tunnels (port forwarding): "TCP tunneling" in the connect menu or a
      peer's menu opens a Port Forward window; `orbitdesk connect <id> --forward
      8080:localhost:80` on the command line

## Round 3, accounts

Built:

- [x] Users in SQLite (Argon2id passwords), roles admin and user, disable,
      delete. The first admin gets a random password (log and
      `initial_admin_password`, mode 0600) or `ORBITDESK_ADMIN_PASSWORD`, and
      must change it at the first login. No API or app token is handed out
      before that change.
- [x] Two-step verification (TOTP): QR code (SVG) and key, confirm with a
      code, codes can't be reused, 10 hashed recovery codes, admin reset.
- [x] Login lockout per user (5 failures in 15 minutes) and per IP address
      (20), logged as alarms.
- [x] Web console at `/`: Devices, Sessions (Disconnect), Audit log
      (Connections, Files, Tunnels, Alarms, Console; filters, CSV), Users,
      My account. Server-rendered (maud), Material 3 light and dark, one small
      script file. Server-side sessions, CSRF on every form, strict CSP.
- [x] API tokens (`tth_`, SHA-256 hashed, optional expiry, revocable) and a
      REST API (README, "API").
- [x] App login: Settings › Account and `orbitdesk login/logout/whoami`. The
      device is bound to the account; the controller's account name is shown
      in the host's accept prompt and connection window.
- [x] Change ID from the app (Settings › Account, the ⋮ menu by the ID,
      `orbitdesk change-id`) and from the console or API, rate-limited and
      audited; an online device gets its new ID at once.
- [x] Audit: connection requests (accepted, rejected, denied, offline, no
      answer), session start and end with duration, files, tunnels, alarms,
      console actions.
- [x] Disconnect from the console: the host closes that session and logs it.

Tested (Linux, X11 under Xvfb, local server): everything above, by a scripted
run against the server (first admin, forced change, CSRF refusal, users, 2FA
with replay and recovery codes, API token, lockout, headers, CSV) and by hand
in the app (log in with a 2FA code, log out, change ID including a taken one,
accept prompt with the account name, Disconnect from the console).

Not tested yet:

- The console behind a real HTTPS proxy or Cloudflare tunnel (the Secure
  cookie flag was only checked with a faked `X-Forwarded-Proto`).
- The console in Safari. In Chrome and Firefox it was tried on Linux.
- The app's account features on macOS.

Gaps:

- Without email set up on the server (Settings › Email), a user who forgets
  their password needs an admin to reset it.
- Admins can't see or revoke another user's API tokens or app logins from the
  console (disabling the user stops them all).
- The API has no endpoints to create users or tokens; that is console only.
- `orbitdesk login`, `logout` and `change-id` connect as this computer for a
  moment. While the app or `orbitdesk host` is running with the same settings
  folder they briefly take over its server connection: the computer can't be
  reached by its ID for about a second, and for up to half a minute when
  several such commands follow each other. What they did stays (seen beside
  `orbitdesk host` on Linux). Use the app's Settings while it's open.
- Console times are shown in UTC.
- In a low window (1280x800) the console's rail starts at its top on every page,
  so the marked place can be below the edge until you scroll.
- Settings, "Ways to sign in": a label on two lines runs out of its pill.
- Lockout and rate-limit counters live in memory, so a server restart clears
  them.
- A disabled device is refused when it registers, but it can still reach other
  computers over the LAN direct connection, which doesn't use the server.
- (Done in round 4: groups and access rules now decide who may connect to
  what.)

## Round 4, control

Built:

- [x] User groups and device groups: create, rename, note, delete (console,
      API). Every user is in one user group and every device in one device
      group; new ones start in the built-in "Default" groups, which can't be
      deleted. Move people and devices on their pages or ticked in bulk on
      the Users and Devices lists.
- [x] Access control, decided by the server when a controller asks to
      connect (`ToServer::Connect`), before the device hears of it: admins
      reach everything; owners their own devices; a user group can let its
      members reach each other's devices (switch on the group's page, with a
      control role); access rules let a user group reach a device group or
      the devices of another user group's members. Someone not logged in is
      let through to the device's own password unless the strategy needs a
      login. Logged-in users without a grant are refused on managed devices
      (with an owner or in a device group other than Default); unmanaged
      devices behave as before, password only. Every refusal goes to the
      audit log with its reason, and accepted ones say why they were allowed.
- [x] Control roles: named permission sets (Full control, View only, Support
      without files built in; more can be made). The server sends the role's
      permissions, narrowed by the strategy, in `Incoming`; the host
      intersects them with its own managed settings and enforces them: input
      is dropped, file requests answer "file transfer isn't allowed in this
      session", tunnel and file sessions are refused up front.
- [x] Strategies: named sets of settings (incoming on/off, accept mode,
      permanent password, one-time password length or off, logged-in
      controllers only, direct LAN on/off, ask every time, lock settings,
      highest quality and frame rate, permissions, record).
      Assigned to a device, a device group, a user group (for its members'
      devices) or as the server default; device > device group > user group
      > default, field by field. Pushed to online devices at once
      (`StrategyUpdate`) and sent at registration. The permanent password is
      turned into a verifier on the device and never shown or sent back.
- [x] The app applies them: managed values in Settings with a "Managed by
      your organization" card, locked controls greyed out, the CLI refuses
      `set-password` and `direct-access` when they're managed.
- [x] Shared address books: every user has "My address book"; more books can
      be made and shared with users or user groups, read-only or read-write.
      Entries: ID, name, tags, note (no passwords). Console page and API.
      The app shows them when logged in (a picker above the address book:
      "On this computer", "My address book", shared books), changes them on
      the server when writable, and reloads when the server says a book
      changed. The first time an account is used on a computer, that
      computer's own address book is copied into "My address book" (once),
      and the app says so. `orbitdesk books` lists, shows and edits them.
- [x] Group, role, rule, strategy and book changes are console actions in the
      audit log.
- [x] No limit on concurrent sessions (six at once to one host tested; the
      code has no cap).

Tested (Linux, X11 under Xvfb, local server, release builds): a scripted
console and API run (groups, bulk moves, roles, rules, strategies, books,
sharing, non-admins refused on groups, roles, rules, strategies and other
people's books); CLI sessions: refused without a grant, owner, not logged in,
View only role (`--move`/`--type` ignored by the host, `--ls` and `--get`
refused, `--forward` refused), same-group with "Support without files",
strategy precedence, managed permanent password and 8-character one-time
password pushed to a running host, "logged-in only" refused by the server and
by the host on a LAN direct connection, host-side permissions on a direct
connection, direct LAN closed by a strategy, incoming off, "ask every time" on a host with no window, six sessions
at once, address book copy at first login and sync between two logged-in
computers (pushed to a running one), editing a shared book from the app
window, read-only book in the app.

Not tested yet:

- The quality and frame-rate cap: the host clamps them, but nothing measured
  the frames.
- "Ask every time" with the app window open (only a headless host, which
  refuses, was tried).
- Strategies on macOS and Windows.

Gaps:

- Recording: a strategy can ask for it and the app shows it, but recording
  itself comes in round 6.
- Changing a strategy doesn't end sessions already running; it applies to
  the next one.
- A user group's strategy applies to the devices its members own; a device
  with no owner only gets its device group's or its own.
- Several access rules for the same pair add their permissions together;
  there is no "deny" rule.
- The address book picker isn't remembered between runs (it starts on "My
  address book" when logged in). Notes on entries show in the console and
  `orbitdesk books`, not in the app window yet.
- Setting a strategy over the API replaces all of its settings (leave
  `permanent_password` out to keep the password).

## Round 5, identity

Built:

- [x] OpenID Connect sign-in, any number of providers (Settings › Single
      sign-on): name, ID (in the URLs), button text, issuer URL, client ID,
      client secret (kept on the server, never shown or sent back), scopes,
      allowed email domains, make users at the first sign-in on/off, link to
      the user with the same confirmed email on/off, user group for new
      users. Discovery, authorization code flow with PKCE (S256), `state`
      and `nonce`, `client_secret_basic` or `_post` as the provider says,
      ID token signature against the provider's JWKS (RS256/384/512,
      PS256/384/512, ES256, ES384, EdDSA; `none` and HMAC refused), then issuer, audience
      (and `azp`), expiry, not-before, issued-at and nonce. The email comes
      from the ID token, or from userinfo when the token has none. People
      are found by the stored (provider, subject) first, then, only if the
      admin allowed it, by an email the provider says is verified; an
      unverified email never links and can't pass a domain restriction.
      The callback is `/auth/oidc/<id>/callback`, shown with a Copy button.
- [x] GitHub sign-in (OAuth app): client ID and secret, optional
      organizations (asks for `read:org` and checks membership),
      GitHub Enterprise addresses. People are found by GitHub's numeric user
      ID; the primary verified email is used for linking only when allowed.
- [x] The state is single-use, expires in 10 minutes, stored hashed, and
      bound to the browser that started the sign-in (a cookie only that
      browser has), so a callback link can't be replayed or handed to
      someone else.
- [x] LDAP / Active Directory: `ldap://` (with StartTLS) or `ldaps://`,
      optional extra CA certificate, bind DN and password (a secret, never
      shown back), search base, filter with `{username}` (RFC 4515 escaped),
      name and email attributes. Orbitdesk searches
      as the bind account, then binds as the user's DN to check the
      password. Empty passwords are refused before the directory is asked.
      LDAP users log in with the normal form (console, app, CLI,
      `/api/login`), and Orbitdesk's two-step verification still applies.
      A Orbitdesk user is made at the first LDAP login, and their name and
      email (counted as confirmed) are refreshed at every login. As in
      RustDesk, LDAP groups aren't used and local users can't be switched to
      LDAP. A Test button checks the
      connection, the bind and a lookup.
- [x] Email (Settings › Email): SMTP server, port, STARTTLS / TLS / none,
      username, password (a secret), From, and a test email button. Sent
      with lettre over rustls.
      - Emailed login codes: each user can turn them on under My account
        (once their address is confirmed), or the admin requires them for
        everyone. 6 digits, 10 minutes, single use, 5 wrong tries, at most 5
        codes a user per 10 minutes (30 an address per hour), stored salted
        and hashed. An authenticator app, when set up, is asked instead.
        Console, app, CLI and `/api/login` all handle it.
      - Users set their address (with their current password) and confirm
        it with an emailed code; admins can set an address, which counts as
        confirmed.
      - Forgotten password: "Forgot password?" on the login page, by
        username or confirmed email. A single-use link, valid 30 minutes,
        stored hashed; a newer link replaces an older one. The page says the
        same thing whether the account exists or not. Not offered to LDAP or
        single sign-on users. Setting a new password signs out the user's
        console sessions.
- [x] Login page buttons for every provider; Settings pages (General,
      Single sign-on, LDAP, Email) with an overview of the ways to sign in;
      the Users list shows how each user signs in; a user's page shows and
      sets their email, emailed codes, linked accounts (unlink) and whether
      their password is checked by Orbitdesk or LDAP; My account lists the
      sign-in methods, links new ones (through the provider) and unlinks
      (only while another way in remains).
- [x] Disabled users can't sign in by any method; the same lockout,
      forced-password-change and audit paths are used. Single sign-on users
      with an authenticator are asked for its code after the provider.
- [x] App and CLI single sign-on: the login dialog has a "Sign in with ..."
      button per provider; `orbitdesk login --sso <provider>` (no provider:
      list them; `--no-browser` prints the link). The app asks the server
      over the rendezvous connection, opens the browser on a one-time page
      bound to this device that expires in 5 minutes, and both sides show
      the same 8-letter code. The browser page names the device and asks to
      check the code before going on to the provider. The app polls over
      the rendezvous connection; the server checks the device and the
      account (disabled?) again before handing out the login.
- [x] Audit: provider, LDAP, SMTP and policy changes (secrets only as "set"),
      single sign-on and LDAP logins (with the provider's name or "LDAP")
      and failures (`sso_failed`, `ldap_error` alarms when the directory
      can't be reached), links and unlinks, app sign-ins started and
      approved, emailed codes sent, failed emails, email changes and
      confirmations, password reset links sent or refused, resets done.

Tested (Linux, local server, all against local stand-ins, no real provider):

- A Python stand-in for an OpenID Connect provider (discovery, JWKS with an
  RSA and an EC key, token endpoint checking the client secret, redirect URI
  and PKCE) and for GitHub (OAuth, `/user`, `/user/emails`, `/user/orgs`):
  good sign-in, auto-create into a user group, same subject maps to the same
  user, ES256, and refusals for a bad signature, another audience, expired,
  wrong nonce, another issuer, `alg: none`, `access_denied`, a replayed
  state, a callback opened in another browser, a forged state, emails outside
  the allowed domains, an unverified email with a domain restriction,
  auto-create off, linking off, linking on an unverified email, a disabled
  user; TOTP after single sign-on; GitHub org restriction (`read:org` asked,
  case-insensitive), mapping by numeric ID after a rename, unverified GitHub
  email not linked; linking from My account; unlinking (refused for the only
  way in). 75 checks.
- OpenLDAP (slapd) on ldap:// with StartTLS and ldaps:// with a private CA:
  good and wrong passwords, empty password, injection attempts in the
  username (`*`, `*)(uid=*`, ...), auto-create, group mapping, admins group,
  a group change picked up at the next login, a local user with the same
  name, an admin switching a user to LDAP, a disabled LDAP user (group
  mapping, the admins group and switching were dropped later, in round 7), a missing
  CA, a wrong bind password, `/api/login`, the Test button. 34 checks.
- An SMTP catcher (aiosmtpd) on STARTTLS with a login and on plain: test
  email (wrong password, self-signed certificate refused unless told),
  confirmation codes (wrong, right, reused), login codes (wrong, right,
  reused, resent, expired), `/api/login` with an emailed code, the 5-codes
  limit, TOTP taking precedence, forgotten password (link, same answer for
  unknown and LDAP users, single use, a newer link replacing an older one,
  old password refused, console sessions signed out), the "required for
  everyone" policy (refused until the admin has a second factor; LDAP user
  gets a code; user without email refused; SMTP down answers 503). 57
  checks.
- App and CLI: `orbitdesk login --sso` against the stand-in (success, cancel in
  the browser, provider failure reaching the CLI, single-use device link,
  device page form from another browser refused, TOTP in the browser, expired
  sign-in, disabled user), and the app's dialog under Xvfb with the browser
  replaced by a script that records the URL: Sign in with Keycloak, the code
  shown in the app and on the page, logged in after the browser finished;
  password login with an emailed code in the app and the CLI.

Not tested:

- No real provider was tried: not Google, Microsoft Entra ID, Okta, Keycloak,
  Authentik or GitHub. Only the local stand-ins above. Provider quirks may
  turn up.
- Not tried against Active Directory, only OpenLDAP.
- Not tried against a real mail provider, only the local catcher.
- The app on macOS and Windows (opening the browser uses `open` and
  `rundll32` there).

Gaps:

- If SMTP breaks while emailed codes are required for everyone, users without
  an authenticator app can't log in with a password (the page and the API
  say the email couldn't be sent). Admins should keep an authenticator app.
- Resetting a password by email signs out console sessions but doesn't revoke
  API tokens or logged-in apps (`tthd_`); an admin does that on the user's
  page.
- A local user wins over an LDAP user of the same name; an admin switches
  such a user to LDAP on their page.
- Microsoft Entra ID doesn't send `email_verified`, so with Entra, linking by
  email never happens and a domain restriction refuses everyone; use Entra's
  own "assignment required" instead. Use the tenant's issuer
  (`https://login.microsoftonline.com/<tenant-id>/v2.0`), not `common`.
- Nested AD groups aren't followed: only direct `member`, `uniqueMember`,
  `memberUid` or the user's `memberOf`.
- Single sign-on users are checked by their provider: the "required for
  everyone" emailed codes don't apply to them (Orbitdesk TOTP does, if set).
- The forgotten-password page needs a public web address (Settings ›
  General or `ORBITDESK_PUBLIC_URL`) and working SMTP; without them the link
  isn't shown.
- Cancel in the app stops waiting, but the browser page stays usable until it
  expires (5 minutes); the login it would make is thrown away because nobody
  polls for it.
- Sign-ins in progress, emailed codes and reset links are kept in the
  database; the limits on how many emails may be sent are in memory and
  start over when the server restarts.
- The protocol gained messages (`SsoProviders`, `SsoStart`, `SsoPoll`,
  `NeedEmailCode`): older apps can't use single sign-on or emailed codes.

## Round 6, host features

Built (first half of round 6; the second half is under "Round 6, scale and
distribution" below):

- [x] Headless host and system service: `orbitdesk service install|uninstall|
      start|stop|status` and Settings › General › "Run as a service". Linux
      systemd user unit (or `--system --user <name>` for an X11 auto-login
      computer), macOS LaunchAgent, Windows service (LocalSystem) that starts
      `orbitdesk host --service` in the console session and again when it
      changes. One host at a time through a lock file: the service steps
      aside while the app is open. The Windows installer has a checkbox for
      it and the uninstaller removes it.
- [x] Session recording: a record button in the toolbar saves picture (JPEG
      tiles, a full frame every 30 s) and sound (Opus) to a `.orbitdesk-rec`
      file in the Recordings folder. The other side sees "They are
      recording". A strategy can make hosts record every incoming session
      (`record_incoming`), saved on the host. Recordings start and end in the
      audit log with their length. A Recordings window lists, plays, seeks
      and exports to AVI (Motion JPEG); `orbitdesk recordings [export]` does the
      same from the command line.
- [x] Sound: the host's output (loopback) goes to the controller as Opus,
      48 kHz stereo, 20 ms frames, 96 kbit/s; a toolbar button mutes it.
- [x] Privacy mode: a new `privacy` permission (last in Permissions; old
      records read it from the Remote restart permission), a strategy switch
      (`allow_privacy`: allowed / not allowed / no change), a toolbar
      button, a "Privacy mode: your screen is black" chip in the host's
      connection window and an audit record.
- [x] Ctrl+Alt+Del, lock and restart from a power menu in the
      toolbar. Restart asks first, then shows "Restarting…" and reconnects
      when the computer is back (up to 10 minutes). Results go back to the
      controller and to the audit log. `ORBITDESK_TEST_NO_REBOOT=1` makes restart
      only log what it would do. (Log out was dropped in round 7: RustDesk
      doesn't have it.)

Tested on Linux only (cloud machine, Xvfb X11 with Composite, PulseAudio,
a local orbitdeskd, no systemd running):

- Sound end to end: a 440 Hz tone played into a PulseAudio null sink on the
  host came out at the controller (written to a WAV with
  `ORBITDESK_AUDIO_DUMP`) at the right pitch and level for 35 s.
- Recording on the controller and, through a strategy, on the host; listed,
  played and seeked in the Recordings window, exported to AVI and decoded
  with ffmpeg (frames match the session's clock).
- Privacy mode: the host's real screen (read with xwd) was black with the
  message while the controller saw the desktop; off again after the session.
- Restart with `ORBITDESK_TEST_NO_REBOOT=1`, then the host killed and started
  again: the controller waited and reconnected by itself. Lock failed here
  (no logind) and the error reached the controller and the audit log.
- Service files: the user and system units pass `systemd-analyze verify`;
  the LaunchAgent plist parses with Python's plistlib. Nothing was installed
  on this machine.

Not done or not tested, by system:

- Windows: Ctrl+Alt+Del is the real
  secure attention sequence only when the host runs as the service (SendSAS,
  called by the service itself when its host asks, and allowed by the
  SoftwareSASGeneration policy the install sets); otherwise the keys are sent,
  which Windows ignores. Privacy mode uses
  `WDA_EXCLUDEFROMCAPTURE` (Windows 10 2004 or later).
- macOS: privacy mode is a black window made by a
  small JavaScript for Automation script through `osascript`, and the visitor
  gets what lies under it (`CGWindowListCreateImage`, which Apple calls
  deprecated; macOS 15 and later capture the window itself otherwise). Sound capture needs macOS 14.6 or later (CoreAudio
  process tap) and asks for permission once. Lock calls
  `SACLockScreenImmediate`, which Apple doesn't publish; where it is gone it
  types Ctrl+Cmd+Q through System Events, which needs the Accessibility
  permission and locks nothing on macOS 26. Either way it says done only once
  the session says the screen is locked.
- Linux: privacy mode needs X11 with the Composite, XFixes and Shape
  extensions; it covers the screen but doesn't block the local keyboard and
  mouse, and it doesn't work on Wayland. Sound needs a PulseAudio server
  (or PipeWire's pipewire-pulse); plain ALSA isn't captured. Lock needs
  logind, xdg-screensaver or dm-tool, and says done only where the session's
  `LockedHint` turns yes; a locker that doesn't set it gets "asked, but it
  doesn't say whether it did". A system unit only works for a computer that
  logs in to X11 by itself.
- Recordings play and export picture only: the player and the AVI have no
  sound yet, though the file holds it. Recordings stay on the computer that
  made them (no upload to the server, no viewing in the web console).
- Sound is one way (host to controller); no microphone from the controller.
- Multiple monitors and the quality settings were not re-tested this round.

## Round 6, scale and distribution

Built (second half of round 6):

- [x] Distributed relay servers: `orbitdeskd relay` (or `ORBITDESK_MODE=relay`)
      runs only the relay and reports to the main server every 10 s with a
      heartbeat signed by its key (HMAC-SHA256). Settings › Relays and
      `/api/relays` add, edit, disable and delete nodes, show health and load,
      and make new keys. The main server picks a relay per session (a custom
      client's preferred relay, then by location since round 8, then the
      least loaded),
      falls back to itself when no node is online, and signs relay tokens per
      node, so a node only admits sessions the main server sent it. The
      sessions page and the audit log show the relay.
- [x] Custom client generator: Settings › Custom clients and
      `/api/custom-clients`. Name, server, accent color, logo, permanent
      password, strategy, device group, preferred relay, settings open,
      locked or hidden. The configuration is signed with the server's Ed25519
      key; the app pins the key on first use, refuses another key, takes the
      branding (window title, Material 3 colors from the accent, logo) and
      enrolls into the group and strategy (`Enroll`). Packages per system are
      made from the release files in `ORBITDESK_CLIENT_DIR`.
- [x] Web client at `/web/`: `crates/orbitdesk-web`, the protocol compiled to
      WebAssembly (wasm-bindgen, web-sys); `cargo xtask web` writes the
      one-line module that starts it. ID and password, screen (JPEG tiles on a canvas), mouse,
      wheel, keyboard, pasting text (Ctrl+V or the "Type it" box), view only,
      Ctrl+Alt+Del, full screen and disconnect. Like RustDesk's web client it
      also has a screen picker for computers with more than one screen, chat,
      file transfer (browse, download files, download a folder as a .zip,
      upload into the open folder) and the other computer's clipboard (a
      "Copy their clipboard" button; view only turns it off, as in
      RustDesk). Each follows the host's permissions. End-to-end encrypted (Noise,
      like the app); the host's key is pinned in the browser's local storage
      on first use. The page hands the browser a ticket tied to the console
      session (`WebHello`), so access rules apply as that user; anonymous use
      is off unless Settings › Web client allows it. The audit log names the
      controller "Web browser". The Docker image, CI and the release's server
      download build it (`cargo xtask web`).

How it was tested (Linux cloud machine, Xvfb, debug builds, local servers):

- Relays: a main server and two relay nodes. Sessions went through relay A;
  after SIGTERM on A the next session went through B; after kill -9 on B and
  30 s the main server relayed itself. A node with a wrong key got 401 on
  its heartbeat.
- Custom clients: API tests (create with a logo, bad color, a GIF, duplicate
  name, provisioning file signature, the four packages' layout, missing
  release file, unknown system, no token, audit records) and console tests
  (multipart form with logo, CSRF refused, edit, remove logo, download).
  The branded app ran from an unpacked Linux package: it enrolled, showed
  "Acme Remote" with the accent and logo, the managed and locked settings,
  and the key's fingerprint under About.
- Web client: WebKitGTK (the engine behind Safari) opened `/web/` signed in
  and, with anonymous use on, signed out, and connected to the headless host
  through relay A. A click and typed keys ran a shell command in an xterm
  on the host; the "Type it" box typed a second one; a paste put its text on
  the host's clipboard (checked with xclip); view only hid the controls and
  Ctrl+Alt+Del; disconnect went back to the form. The audit log showed
  "Web browser" with the user (or none when signed out). Later, against a
  headless host: chat both ways, the file list, a download (byte for byte),
  a folder as Docs.zip (300 KB file and a subfolder, identical), two uploads
  (one 200 KB, checked), and the host's clipboard reaching the page.
  Unit tests cover
  the session state machine (password retry, pinned and changed keys,
  refusals) and the key map; the server's tests cover tickets (a disabled
  user, an ended or half-finished console session, the setting off).

Not done or not tested:

- The web client: no tunnels, sound or recording (RustDesk's web client has
  none of these either); clipboard is text only, no images. The screen
  picker was only tested by unit tests (the test X server had one screen).
  Rename and delete aren't offered from the browser. Downloads are kept in
  memory, up to 1 GB each. Tested in WebKitGTK, Chrome and Firefox, not in Safari, and
  never over HTTPS (it needs `wss://` behind HTTPS like the app). Input was
  tested with events from a script, not a person; IME, dead keys and other
  keyboard layouts weren't tried. A host's changed key can be accepted with
  "Forget the old key" (like the app's prompt).
- The Docker image build wasn't run here (no Docker daemon); its web stage
  was run by hand (the same `sed` and the web build). CI's wasm
  job and the release's web step haven't run yet.
- Relays: a node killed without warning can still be picked for up to 30 s,
  and its sessions drop (the apps reconnect, through another relay). No
  relay-to-relay traffic. Bandwidth limits per node aren't there.
- Custom clients: the server can't sign the macOS app again after its change, so
  macOS calls it damaged until the line in its README.txt is run; the Windows package holds the release's setup.exe,
  which installs under the custom name with the signed settings beside it
  (no installer is built per client); packages need the release files in the
  clients folder.

## Round 7, RustDesk only

Andrew set the scope to RustDesk's features, free and paid, and nothing else.
These were dropped because RustDesk doesn't have them:

- LDAP group mapping, the admins group and group search base (RustDesk's
  LDAP only checks passwords and makes the user).
- Switching a local user to LDAP, and the LDAP "auto-create" switch (LDAP
  users are always made at first login).
- Preauthorized sessions (a strategy letting a logged-in controller in
  without the device's password).
- Chat as its own permission: chat now comes with any session that shows the
  screen or files, as in RustDesk.
- Log out in the remote power menu (RustDesk has lock, restart and
  Ctrl+Alt+Del).

Added from RustDesk Pro in round 7:

- [x] Custom client direction: both ways, incoming only (just the ID and
      password; it can't connect out) or outgoing only (nobody can connect to
      it). The console sets it, the signed config carries it, the app hides
      the side it doesn't use, and the server refuses sessions the wrong way.
- [x] Force logout: an admin logs a user out of the console and every
      logged-in app at once (console button and `POST /api/users/{id}/logout`).
      API tokens for scripts keep working.
- [x] Two-step verification required per user: until it's set up the
      console shows only its setup, app and CLI logins are refused with a
      message, and the user can't turn it off.
- [x] Log retention: Settings › General keeps the audit log for a number of
      days (0 keeps everything); older entries are deleted every hour.
- [x] API token permissions: per area, read and write, read only or none
      (the token list shows them). Tested live: allowed reads, refused
      reads and writes (403), `/api/me` open to every token.
- [x] Invite by email: Users › Invite by email sends a link to choose a
      password (one use, 7 days); "Send a new invite" on the user's page
      replaces it until they log in. Needs email and the public address set.
      Tested live with a local mail sink.

- [x] Strategies can be turned off (devices skip them, falling back to
      the next strategy that applies) and duplicated in the console.
- [x] IP whitelist: Settings › Security in the app, or a strategy, lists
      addresses and ranges (`192.168.1.0/24`, IPv6 too) allowed to connect.
      Others are refused before the password, over the relay and on the
      LAN. Empty lets everyone in. Tested live: refused outside the list,
      connected inside it.
- [x] `orbitdesk assign` (RustDesk's `--assign`): with an API token, files the
      computer under a user, strategy, device group, note and an address
      book entry. Tested live, including a read-only token, an unknown
      strategy and a bad token.
- Wire format note: this round added fields and messages, so the server and
  the apps need upgrading together (an older app can't read a newer
  server's strategy, and the other way round).

Kept though RustDesk lacks them: the login lockout after wrong passwords
(protects accounts), GitHub sign-in (asked for), and the CLI (tests use it).

## Round 8, more RustDesk

- [x] Connection notes (RustDesk Pro's "note on connection"): the app asks
      for a note when a session you started ends (Settings › General, or a
      strategy's "Ask for a note"), and the pencil in the toolbar adds one
      during the session. The server stores it in the audit log next to the
      session, only from the controller of that session. Tested live in the
      app and with `orbitdesk connect --note`. Not possible for direct LAN
      sessions, which the server never sees.
- [x] View options like RustDesk's toolbar: original size (scrolls with the
      mouse when it is bigger than the window), shrink to fit, stretch to fit;
      the remote cursor; a quality monitor (fps, speed, delay); view only;
      swap mouse buttons; reverse wheel; lock the computer when the session
      ends; clipboard sharing off. Saved per computer. Tested in the app on
      Linux. The host reads its pointer with enigo, which may not work under
      Wayland. "Follow remote cursor" and "follow remote window" are not done.
- [x] Switch sides: the controlled computer connects back with a one-time
      token (good once, for 30 seconds, only from that ID) and the first
      session closes. Tested live between two apps. Needs the app open on
      both sides, and the app (not the background service) sharing the screen
      on the side that asks; LAN direct sessions can't switch.
- [x] Voice call: asked from the session toolbar, answered or declined in
      the connection window, Opus both ways, hang up from either side.
      Tested on Linux with PulseAudio test sources (sound arrives both
      ways). Not tried with real microphones, on Windows or on macOS (macOS
      will ask for microphone access). No echo cancellation yet, so
      headphones work best.
- [x] Tabs as windows: "Move to a new window" in the screen menu moves a
      tab to its own window without reconnecting, and Settings › General can
      open every session in a new window. "Keep this window on top" (the
      screen menu) uses the system directly, since GPUI has no switch for it:
      _NET_WM_STATE_ABOVE on X11, HWND_TOPMOST on Windows, a floating window
      level on macOS. Tested on Linux (X11 with Openbox); the Windows and
      macOS code builds but wasn't run. Not possible on Wayland, which
      doesn't let apps do it. Dragging a tab out of the window isn't done
      (GPUI 0.3 can't drag between windows), and a moved tab can't go back.

- [x] Admin roles (RustDesk Pro's console admin roles): global, individual
      and group roles with RustDesk's 34 permissions and numbers; the server
      refuses a permission the role's type can't have, and the type is fixed.
      Group roles name target user groups and device groups, and can include
      devices in no group. One check decides everywhere (console, API,
      bulk moves); lists of users, devices and audit records show only what
      a role covers. Holders can't manage admins or other role holders, and
      only admins manage roles, settings, sign-in, relays and other people's
      tokens. Console page at Admin roles, API at `/api/admin-roles`, and an
      "Admin roles" token scope. Audited. Tested with unit tests (scoping,
      types, cleanup) and a real HTTP round trip; the console pages were
      built but not clicked through in a browser. Not used yet, because
      Orbitdesk has nothing they change: users.edit_note, users.change_strategy,
      users.change_control_role, users.edit_display_name and audits.edit.
      Changing a device's ID stays with its owner and admins (RustDesk has no
      permission for it). Sessions and address books don't follow roles.
- [x] Relay choice by location (RustDesk Pro's GeoIP): with MaxMind's
      GeoLite2 City database in the data folder (or `ORBITDESK_GEOIP_FILE`), each
      session goes through the online relay nearest the two computers, then
      the least busy. Geo override per relay and for this server's own relay,
      a Reload button, and a new file is picked up within a minute. This
      replaces the "networks" (IP prefixes) of round 6, which RustDesk
      doesn't have; old values are ignored. Tested with MaxMind's
      GeoIP2-City-Test database (set `ORBITDESK_TEST_GEOIP` to run that test)
      and in the console; not with the real GeoLite2 file, which needs a
      MaxMind account. Computers on a private network have no location, so
      their sessions go by load.

## Round 9, media and platform

- [x] NAT hole punching (RustDesk's UDP punching): the server answers STUN
      binding requests on UDP (same port as the web, 21800/udp), both apps
      learn their public address, swap it through the server right after the
      host accepts, and punch a UDP path through both routers. The session
      then runs over QUIC on that path, with the same Noise encryption and
      pinned keys inside; the host's QUIC certificate is throwaway. The host
      tries the relay and the punched path at the same time and takes the
      first that works; the controller tries punching for a few seconds and
      falls back to the relay. "Enable UDP hole punching" in Settings ›
      Network, and a strategy that turns off direct connections also turns
      this off. Tested with unit tests (STUN against RFC 5769's sample,
      punching and QUIC on loopback, no path) and live between two apps and a
      server on one machine, both on and off on each side. Not tried through
      real routers yet: symmetric NAT (many mobile networks) won't punch and
      uses the relay. IPv6 candidates and TCP punching aren't done. A server
      behind a Cloudflare tunnel gets no UDP: set `ORBITDESK_STUN_ADDR` to a
      reachable `host:port` or leave punching to fail over to the relay.
      Older apps keep using the relay.
- [x] H.264 video (one of RustDesk's codecs), built from Cisco's OpenH264
      source (BSD-2, C++, about the only part of the app that isn't Rust).
      Settings › Display › Codec: Auto (H.264), H.264 or JPEG tiles. The
      host encodes the whole screen with OpenH264's screen-content mode at a
      bitrate set from the quality and fps, and falls back to JPEG tiles for
      the rest of the session if the encoder fails. Recordings, the web
      client and older apps use JPEG tiles. Tested with unit tests (odd
      sizes, colours, key frames) and live on Linux (H.264 and JPEG, same
      picture). Not done: VP8, VP9, AV1 and H.265, hardware encoding,
      adaptive bitrate, 4:4:4, and a codec choice inside the session. AV1
      (rav1e) was tried and dropped: it held 3 to 4 frames back even in
      low-latency mode. Patents: H.264 is covered by patents in some
      countries. Cisco pays the licence only for its own prebuilt binary,
      and this build compiles the source, so check this before shipping
      builds commercially where that matters.

- **Session menus (part).** The actions button is a lightning bolt, as in
  RustDesk. Its menu: Transfer file, TCP tunneling, Note, Insert Ctrl + Alt
  + Del, Insert Lock, OS password (typed over there with Enter, not saved),
  Send clipboard keystrokes, Take screenshot (PNG in Pictures/Orbitdesk),
  Restart remote device and Switch sides. The display menu lists the
  resolutions of the display shown; picking one changes it over there, and
  the host puts the old size back when the session ends. Linux (X11 RandR)
  tested live; Windows (ChangeDisplaySettingsEx, temporary) compiles but
  isn't run; macOS (Core Graphics display modes) only builds in CI. Also
  in the display menu: Custom quality (image quality and fps), Codec
  (Auto, H.264, JPEG tiles) for this session, and Full screen. View
  options, saved per device: Scale N% (custom scale, 10 to 1000%), scroll
  with the mouse or with scroll bars, follow remote cursor, follow remote
  window focus (switches display), zoom cursor, and keyboard Map mode
  (keys by position) or Translate mode (typed text). The toolbar has a pin;
  unpinned, it hides when the mouse moves down the screen. Long menus
  scroll. Follow window focus and display switching on follow aren't
  tested live (the test machine has one display). Not done: relative
  mouse mode (GPUI has no pointer lock or cursor warp). Block user input is
  in round 12.
- [x] Displays in separate windows (RustDesk's "Show displays as individual
      windows", Settings › General › Remote windows): a session opens one
      window per display of the other computer, each its own session.
      Off by default. Not tried with two real monitors (the test machine's
      fake monitors aren't listed by the capture library).
- [x] Clipboard pictures and files, both ways. Pictures go as PNG. Copied
      files and folders go as a transfer into a temp folder on the other
      side, which then holds them on its clipboard, up to 2 GiB; needs the
      clipboard and file transfer permissions and is audited like
      transfers. Tested on Linux X11 (xclip), where a copied picture only
      shows up for programs that ask for PNG.
- [x] Frame rate up to 240 (RustDesk stops at 120; asked for). The custom
      quality dialog goes 5 to 60, then 75, 90, 120, 144, 165, 200 and 240.
      A strategy's max_fps in the console replaces the ceiling, higher or
      lower, from 1 up. Above 60, what you actually get depends on how fast
      the host can capture and encode and on the network. Wire change: the
      fps fields are 16-bit now, so upgrade the server and all apps
      together.
- [x] Terminal (RustDesk's "Terminal" connection): a shell on the other
      computer in its own window, on a pseudo terminal, with a permission
      switch and audit. It runs as the user the host runs as, which is
      SYSTEM or root under the service. Tested on Linux; the Windows
      ConPTY path builds but wasn't run.
- [x] View camera (RustDesk's "View camera"): shows the other computer's
      camera, with its own permission and accept prompt; a computer with no
      camera says so. Built on nokhwa (V4L2, Media Foundation,
      AVFoundation). Not tried on a real camera yet. macOS will ask for
      camera access the first time.
- [x] Wayland. The host asks the desktop portal to share the screen, and
      the mouse and keyboard where the desktop offers RemoteDesktop (GNOME,
      KDE). The picture comes from PipeWire. The portal's restore token is
      saved, so the person is asked once where the desktop supports that.
      On wlroots desktops (sway, Hyprland), which share the screen but not
      input, input goes through enigo's virtual keyboard and pointer. If
      the person says no, the other side is told so. Tested: reading a
      PipeWire video stream (right colours, stride), and the portal session
      on headless sway up to the start, where sway's portal needs a GPU
      this test machine doesn't have. On GNOME 46 the
      RemoteDesktop path ran for 0.2.0, on a virtual machine; KDE and sway
      haven't been tried. The login
      screen isn't reachable on Wayland (round 12 has DRM capture).
- [x] Languages (RustDesk's "Language"): Settings › General › Language,
      following the system by default, with 15 translations: Indonesian,
      Spanish, French, German, Brazilian Portuguese, Italian, Dutch, Polish,
      Russian, Turkish, Vietnamese, Simplified and Traditional Chinese,
      Japanese and Korean. The translations are machine-quality and need a
      native speaker's check. Still English: error messages from the
      connection and some platform messages. Chinese, Japanese and Korean
      need a system font that has them.
- [x] Fixes found on the way: the host no longer spins a CPU core at 100%
      during sessions without a screen (terminal, files), and a refusal
      over a direct path now reaches the other side instead of showing as
      a lost connection.
- [ ] Virtual display: moved to round 12. RustDesk's Windows virtual
      display needs a signed display driver, which needs a Microsoft
      hardware dev account and EV certificate; that isn't possible here, so
      Windows stays without it unless that changes. Linux headless (a
      virtual X display with a desktop session when no monitor is attached)
      is the part planned.

## Rounds 10 to 12, client options, console parity, Windows and Linux extras

Upgrade the server and every app together: these rounds add fields and
messages (permissions, control roles, address books, actions, the print job,
the Linux sign-in), and older apps can't read them.

Tested here (Linux, X11 under Xvfb, local server):

- Security options, remembered and default passwords, the two-step check
  with trusted devices, the proxy (SOCKS5 with a password, through a local
  test proxy), config export and import and the command-line options.
- Control roles, the audit log with its alarms, address books (shares,
  recycle bin, tag colours, passwords) and device edits: server tests and the
  console pages.
- Block user input on X11: the physical mouse and keyboard switch off and
  back on (an ignored test, `DISPLAY=:99 cargo test -p orbitdesk-desktop blocks_and_unblocks -- --ignored`).
- Linux headless: with no desktop, a wrong Linux password is refused, the
  right one starts Xvfb and the account's desktop (openbox here) as that
  account, and the session shows it. The login screen part (following the X
  display in front) found and shared another display from its processes.
- RDP: the forward to port 3389 is the ordinary port forward, which is
  tested; starting mstsc isn't (Windows).

Not done or not tested:

- macOS: block input's event tap needs Accessibility permission;
  the RDP item opens an `rdp://` link, which needs an RDP app that takes it.
- Wayland: block input is refused there (no way to switch devices off).
- Linux: the login screen works for X11 greeters only (a Wayland greeter, as
  GDM's default, can't be captured, the same as RustDesk). RustDesk's DRM
  capture isn't done. Linux headless needs Xvfb and the system service
  (root); the desktop it starts is the first one in /usr/share/xsessions.
- Windows virtual display: needs a signed display driver (Microsoft hardware
  account and EV certificate), so it stays out.
- Address-book passwords are stored on the server so the apps can use them;
  anyone with read access to the book can connect with them, as in RustDesk.
- Devices must be disabled before they can be deleted, as in RustDesk Pro.
- Microsoft 365 email OAuth and LDAP search scope were tested against local
  stand-ins only.

## Round 13, UI cleanup and polish

Done in the app (Linux, light and dark theme, checked in screenshots):
online dots on the peer cards from the server (registered devices only), a
build with no warnings, settings sections that open at the top, About rows
that line up, the Linux service text, plain words for connection errors in
the status bar, the brand name in every string that names the app, the
password box focused when a session asks for it, and peer card colours dark
enough for white text.

Not done or not checked:

- The web console was checked as text (every page answers, no empty tables
  without a message), not looked at in a browser: there's none here.
- The web client wasn't looked at in a browser either.

## Round 14, optimization

Measured here (Linux, release build):

| What | Before | After |
| --- | --- | --- |
| Audit log, filter by computer (500k rows) | 59 ms | 0.02 ms |
| Audit log, date range (500k rows) | 36 ms | 0.2 ms |
| Audit retention clean-up count (500k rows) | 26 ms | 0.1 ms |
| Session's host lookup (500k rows) | 48 ms | 0.01 ms |
| App binary, Linux x86_64 | 115 MB | 79 MB |
| Host CPU, still 2560x800 screen at 30 fps (X11) | 48% of a core | 9% |
| Server image base | debian-slim (116 MB) | distroless cc (37 MB); whole image 59 MB |

- Database: indexes on the audit log's time, computer and session, and on
  devices', tokens' and web sessions' owners; WAL with synchronous=NORMAL
  (durable across crashes of the server, can lose the last moment of
  writes on a power cut).
- App size: only the Rounded Material Symbols font is built in (the app
  and the kit draw nothing else); a test loads every icon they draw.
- Linux X11 capture: one X connection, shared memory when the X server is
  local, and no conversion or comparison when the picture didn't change.
  Wayland keeps xcap and the portal; ssh -X falls back to the socket.
- Server image: distroless (no shell), same user id 10001 so data volumes
  keep working; `orbitdeskd health` is the health check. Built and run here:
  healthy, console and web client answer, `orbitdeskd doctor` works in it.

Not done or not measured:

- Windows and macOS capture weren't touched or measured (never run here).
- Release settings stay at thin LTO and 4 codegen units: full LTO would
  make every release build much longer for a few MB.
- Frame latency and bandwidth per codec weren't measured on a real network.
- App start time and memory weren't compared (no earlier numbers).

## 0.1.2, speed

Measured here (Linux x86_64, 4 cores, release build, 1920x1080, quality
70). "Screenshot" is orbitdesk's own login screen tiled to fill the picture;
"busy" is a synthetic desktop with text and a noisy photo. Benchmarks:
`cargo test --release -p orbitdesk-desktop bench_ -- --ignored --nocapture`
(`ORBITDESK_BENCH_IMAGE=<png>` for a real picture).

| What | Before | After |
| --- | --- | --- |
| Host: code a full frame, screenshot | 16-19 ms | 3.3-3.7 ms |
| Host: code a full frame, busy | 25-28 ms | 6 ms |
| Host: code a changed 400x300 window | 2.2 ms | 1.2 ms |
| Host: X11 colour swap of a frame | 2.2 ms | 1.0 ms |
| Host: picture to H.264 input (YUV) | 6.0 ms | 2.0 ms |
| Viewer: decode a full frame, screenshot | 5.5 ms | 1.8 ms |
| Viewer: decode a full frame, busy | 13-17 ms | 5.3 ms |
| Viewer: H.264 output to picture | 6.7 ms | 2.1 ms |

- JPEG: the encoder's SIMD (AVX2, picked at run time; plain code on CPUs
  without it and on ARM), and it reads the picture's RGBA as it is instead
  of a copied RGB picture. On one core a full screenshot frame is
  11.3-11.8 ms (was 16-19), so that is about a third less work.
- All cores: a full frame is cut into one band per core (up to 8, in whole
  16-row blocks) and the bands are coded at once; changed tiles are coded
  and decoded in parallel; the colour conversions run by rows. Frames are
  about 2% bigger for the extra band headers. Every viewer (app, web
  client, recordings) already drew frames from many tiles, so the protocol
  is the same.
- The colour swaps (X11 capture, the viewer's drawing) work on whole
  pixels at a time. A test checks the YUV conversions give the same bytes
  as before.

Not measured: Windows and macOS (never run here), Apple silicon (no AVX2,
so only the parallel part applies), a real network, and the GPU side of
drawing in the viewer.

## Size and memory

Measured here (Linux x86_64, release builds; memory with the app on its
home screen in a virtual X display).

| What | Before | After |
| --- | --- | --- |
| Desktop app (`orbitdesk`) | 75.5 MB | 47.5 MB |
| Server (`orbitdeskd`) | 14.4 MB | 12.4 MB |
| App code in memory | 35 MB | 30 MB |
| Server memory, idle | 11.5 MB | 10.7 MB |
| CI build files kept | 90 days (about 7.5 GB) | 7 days |

- Icons: the app no longer carries the 15 MB Material Symbols font. build.rs
  draws the 139 symbols the app and the kit use (assets/symbols.txt) to SVG,
  outline and filled, and only those go in. A test checks that every icon the
  app and the kit's icon list ask for is there and is what the font draws; a
  symbol that's missing (after a kit upgrade, say) draws as the help symbol
  and is named in the log.
- Release builds use whole-program optimization in one unit (`lto = "fat"`,
  `codegen-units = 1`): about 10 MB off the app and 2 MB off the server. The
  release build takes longer (about 12 minutes for the app here, was about
  5) and needs about 4.5 GB of memory for the last step. Coding a full frame
  is about a tenth slower (3.8-4.5 ms, was 3.4-3.6 ms, screenshot); changed
  windows and decoding are the same within the noise.
- Translations: only the language in use is loaded.
- CI: build files (the release packages, the web client) are kept 7 days,
  not 90; only main saves Rust build caches (pull requests use main's), and
  the server image check no longer uploads a build record every run.

Not changed: the server was already small (no frame copies in the relay,
one previous frame on the host). Most of the app's memory on a real
computer is the graphics driver and the system libraries, not orbitdesk.

## Known gaps

- File manager: no rename button yet (the protocol supports it), no "show
  hidden files" switch (dot files are hidden), no drag and drop, no resume of
  a broken transfer, and it doesn't ask before overwriting (it keeps both by
  naming the new copy "name (1)").
- A headless host (`orbitdesk host`) logs chat messages but can't reply.
- A headless host (`orbitdesk host`) has no window, so it only takes passwords, never "click to accept".
- Peer cards: the OS icon only shows after a first connection.
- Port forwarding: the list of forwards isn't saved, so you add them again
  each session. TCP only, no UDP.
- Anyone the host lets open a tunnel can reach any address and port the host
  can reach, as in RustDesk. There's no list of allowed targets yet; the
  host's "TCP tunnel" switch in the connection window turns it off for that
  session.
- While anyone's voice is played in a call, nobody connected is sent the
  computer's sound, as the recording of the speakers would carry that voice.
  Keeping the sound would take leaving Orbitdesk's own playing out of the
  recording: process loopback on Windows, a tap without this process on macOS,
  the other programs' streams on Linux.
- The Windows service takes its settings from the account that set it up (see
  SECURITY.md). To close that: the service keeps its settings under
  `%ProgramData%`, which SYSTEM and administrators alone can write; turning it
  on copies the account's ID and password there; Settings changes them through
  an administrator prompt and the service reads them again; the account's own
  settings no longer steer the service.
- A service set up by SYSTEM keeps its settings in SYSTEM's profile, and moves
  them there from the Default or Public profile when it is set up again or
  upgraded (see SECURITY.md). The `.msi` and the installer were run over such a
  service of 0.1.2 on Windows Server 2022: the settings moved, the ID and password stayed.
  There the app and the service have IDs of their own, and both accept
  connections while the app is open. The app's Settings don't warn where the
  move failed: `orbitdesk service status` does, the installer says so, and the
  `.msi` can only leave code 3 in its log: it ends as if all went well, and the
  move isn't tried again by itself. Settings found in the Default
  profile with no service to use them are moved at the next setup by SYSTEM,
  unless SYSTEM has settings already; uninstalling leaves them.
- Accounts that Windows made from the Default profile while the settings lay
  there still hold a copy of the computer's key. To find them: the service
  writes its computer's ID (no secret) under `HKLM\SOFTWARE\Orbitdesk`; an app
  whose own settings have that ID, while the service is registered on another
  folder, takes a new key and ID and drops the server secret and the permanent
  password, keeping the rest. Not built.
- Until then the service's host follows links and junctions in the account's
  settings folder, which adds nothing to what its settings already allow. A
  look before each write can be raced, and Windows' redirection guard would
  also stop the host following a person's own junctions in file transfers.
  Both go with the change above.
- A service that 0.1.2 or earlier set up from a folder others can change goes
  on until somebody sets it up again, and an update of that copy leaves it
  running the old version until Windows restarts.
- Upgrading with the `.msi` removes the service with the old version and
  registers it again with the same settings folder. Between the two nobody can
  connect through it, and there is no service if registering fails or the
  upgrade is rolled back after the removal (neither was tried). Repairing with it leaves the
  service as it is: one that is gone is turned on again in Settings.
- A command that writes settings (`set-password`, `direct-access`,
  `set-server`, `--config`, `book`) counts in a running app or host within a
  second. One left running from 0.1.2 or earlier doesn't follow the file: the
  command says so and fails, but only where that program shares the computer.
- A command writes the settings of the account that runs it. While a service of
  another account shares the computer, `set-password` there succeeds and says
  nothing: that service keeps its own password.
- Wake-on-LAN only knows a computer's network card after it has been seen on
  the Discovered tab once, and it only reaches the same network (no relay
  through the server yet).
- "Lock the computer when the session ends" is done by the host, however the
  session ends, with these exceptions. A host program that is itself killed or
  crashes (Task Manager, the installer's `taskkill /F` on an app that didn't
  close, a pulled plug) locks nothing: nothing is left to do it. With 0.1.2 on
  either side it is as in 0.1.2: locked only when the visitor presses
  Disconnect. On Windows a computer set never to lock still says it did, as
  Windows doesn't say (`LockWorkStation`).
- With H.264 a film doesn't get lighter than about 380 KB a second, however low
  the quality: pictures are never skipped, as a skipped one would stay missing
  on a screen that then stands still. On a very slow line, lowering the quality
  makes moving pictures only about a quarter lighter.
- When an organization's permanent password is taken back, the computer has none:
  one that was set there before is gone, and nothing says so. Nobody gets in
  with either.
- Linux, privacy mode: a desktop background that is painted on the screen itself
  and not in a window (feh, xsetroot) is black for the visitor. Windows are shown.
- `orbitdesk discover` doesn't keep a computer's network card address, so Wake
  by ID can't use what it found.
- Wayland (GNOME): a letter that the controlled computer's keyboard layout doesn't
  have is lost: "Tiếng Việt" typed on the other side arrives as "Ting Vit" on a US
  layout, and nobody is told. Copied and pasted it arrives whole, where the desktop
  has XWayland, as GNOME usually does.
- Linux, X11: in a long text sent at once, a few letters that the layout there
  doesn't have, such as Vietnamese ones, can come wrong or get lost, and the mouse
  can be stuck for up to a minute after it. Typed by hand they came right.
- Commands such as `orbitdesk get-id` write log lines to standard output as
  well. `RUST_LOG=off` leaves the answer alone.
- Windows: piped through PowerShell, letters beyond ASCII in a command's answer come
  out wrong, as PowerShell reads them in the old code page. In its window they
  are right.
- A damaged `config.json`: the app opens nothing and says why on standard error
  only, and a service starts its host again and again. Mend the file, or move it
  away to start anew, with a new ID.
- macOS: a program on the controlled Mac that reads how far the mouse moved, and
  not where it is (games, some 3D tools), gets that distance reversed. The
  pointer itself goes where it should.
- macOS with an input method, typed to from the web client or in Map mode: the
  letters go as keys, so the input method takes them as from the Mac's own keyboard.
  With Telex "as" becomes "á"; with Pinyin, characters that no key has are lost while
  it composes. The app's own default mode sends text.
- macOS: a shortcut with a sign that needs Shift on the Mac's layout, but not on the
  other side's, is pressed without it: Command+"." is Command+";" on a French Mac.
- macOS, from the web client or the app: Command+"+" presses the keypad's plus, which
  some programs don't take for their zoom; Command+"=" works. Command+Shift+3, 4 and 5
  from a US keyboard work on a Mac with a US layout only.
- macOS: a turn of the wheel sent at the same moment as a move can scroll what was
  under the pointer before it.
- macOS: a host opened as an app without a window (`open … --args host`) holds up
  a restart until somebody answers macOS's question, while the visitor reads that
  it is done. The app with its window and the service don't.

## Release round

Built: CI on every pull request (build and test on Linux, macOS and Windows,
plus the server image), a Release workflow for `v*` tags (Linux tar.gz, macOS
Orbitdesk.app zips for Apple silicon and Intel, Windows installer and zip, server
binary, SHA256SUMS, GitHub Release, `ghcr.io/fablepeak/orbitdeskd`), the Windows
version resource (product name Orbitdesk and the version), and the README's code
signing policy.

Still open:

- The Windows files aren't signed: that needs a code signing certificate and
  a signing step in the workflow.
- macOS builds are signed ad hoc only, not with a certificate, and not notarized
  (needs an Apple Developer account), so the first launch needs System Settings ›
  Privacy & Security › Open Anyway and an administrator's password, and macOS
  wants Screen Recording and Accessibility allowed again after every update.
- No app icon yet ("logo later"): the installer, .exe and Orbitdesk.app use the
  default icons.
- The server image is built for x86_64 only, not arm64.
- The first image pushed to ghcr.io may start out private; if so, set the
  `orbitdeskd` package to public under the GitHub profile's Packages tab.
- Linux ships as a .deb, an .rpm, an AppImage and a tar.gz (no Flatpak).
- The Windows installer is Orbitdesk's own Rust program (crates/orbitdesk-setup,
  built by `cargo xtask windows-installer`), replacing Inno Setup. It installs
  for this user or for everyone, adds Start menu and desktop shortcuts, can
  install the Orbitdesk service (for everyone), registers in Settings › Apps and
  takes /S, /ALLUSERS, /DESKTOP, /SERVICE, /NORUN and /D= for silent installs.
  It was cross-built on Linux (Wine crashes on this cloud machine, so it
  wasn't run here); CI runs a silent install and uninstall on Windows. Its
  window was used on Windows Server 2022 and 2025. It isn't signed,
  so SmartScreen warns.
