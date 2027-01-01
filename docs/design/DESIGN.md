# Orbitdesk design

The look and behavior of the Orbitdesk desktop app. The clickable prototype is
[orbitdesk.html](orbitdesk.html): open it in a browser. Where this page and the
prototype differ, this page wins. Where this page is silent, nsh's own Design
Guides (`.claude/skills/nsh-design-guides`) decide.

The app is built on [nsh](https://nsh.dev). Its first interface (GPUI,
Material 3), which this design replaced, is in the history.

## The idea

Your computer stands in the middle of a turning plate. The computers you can
reach stand on rings around it: up to five share the inner ring, evenly round
it; of more, online ones take the two inner rings and offline ones the edge.
Picking one turns the plate until it faces you, and its card opens. No name is
put under the bar or the card. The product name says the same thing.

The plate holds at most 15 computers besides yours. When there are more, a
button at its lower left says how many and opens the list, where all of them
are.

Three rules keep the 3D useful:

1. **Anything you read or type into is flat at rest.** Tilt is for arriving,
   leaving and choosing.
2. **Nothing moves by itself.** The scene is drawn only while something
   changes. No idle spin, no floating.
3. **There is always a flat way.** Home has a list view with the same actions.
   Settings › General › 3D scene has Full, Still and Off, and the app starts
   in the list when shaders aren't available.

A computer without a graphics card has no plate: on Windows the plate's shader
would take the Basic Render Driver from the other computer's screen, and with
no adapter at all nsh draws neither. Home is the list, the setting is shown
locked with the reason (the saved choice stays), and with no adapter the screen
of a session or a recording is drawn by the processor, into an image, at most
15 times a second.

## What draws the 3D

Only what nsh documents:

- **The scene** is one fragment shader (the prototype's `FS`, in GLSL; nsh
  takes WGSL, entry `fn shade(uv: vec2f) -> vec4f`). It finds the plate, rings,
  monitors and shadows by ray intersection. No meshes, no textures.
- **The labels** are normal text over the shader. They are placed with the
  same camera, computed on the CPU (`project()` in the prototype). On a
  crowded plate a name keeps off this computer's screen first, then off the
  others', and may stand higher or to a side of its own.
- **Panels, popups and the session deck** use perspective with rotateX or
  rotateY on one element, plus scale, translate and z-index. No `translateZ`
  and no `preserve-3d`: nsh doesn't document them.

Uniforms: camera (middle, zoom, pitch, distance), `spin`, up to 16 devices
(`x, z, scale, angle` and `r, g, b, state`), the mark under the chosen one,
light or dark, and the antialiasing step. While the camera moves the shader
takes fewer samples per pixel, and at rest it draws one sharp frame.

## Tokens

Defined once in the theme. Screens never use raw values.

| Role | Light | Dark |
|---|---|---|
| `stage` (behind everything) | `#1c6571` | `#0b2c34` |
| `stage_foreground` / `stage_muted` | `#f4f8f6` / `#c4dedd` | `#f4f8f6` / `#8fb3b5` |
| `rail` | `#144f59` | `#08232a` |
| `card` / `muted` | `#fbfaf6` / `#eceae1` | `#12393f` / `#1b4850` |
| `border` | `#d6d3c6` | `#2c5c64` |
| `foreground` / `muted_foreground` | `#10292e` / `#4b6469` | `#eef5f3` / `#a5c1c2` |
| `primary` / `primary_foreground` | `#ff7a59` / `#2a0d04` | same |
| `primary_edge` (the button's lower edge) | `#c44a2b` | same |
| `success` | `#0e7a5c` | `#5fdcb0` |
| `stage_success` (on the stage, dark in both) | `#5fdcb0` | `#5fdcb0` |
| `danger` | `#b3261e` | `#ffb4a9` |

- Type: Be Vietnam Pro (OFL), 400 to 700, bundled with the app. It was drawn
  for Vietnamese, so stacked accents stay clear at small sizes. Sizes 12, 13,
  15 (body), 17, 22 and 27 (the ID). IDs and codes use tabular numerals.
- Radius: 20 panels, 16 popups, 12 controls, 10 inside a segmented control or popup.
- Spacing: 4, 8, 12, 16, 20, 24.
- Pointer targets are at least 38 high.

Motion:

| Token | Value | For |
|---|---|---|
| `instant` | 120 ms | hover, press |
| `fast` | 180 ms | a control's state, a popup opening |
| `base` | 260 ms | the sliding selection, a view cross-fading, a card changing |
| `slow` | 360 ms | panels tilting in, the list and the scene swapping |
| `flip` | 600 ms | the sign-in card turning over |
| ease | `cubic-bezier(.2,.8,.2,1)` | everything that arrives |
| scene | exponential approach, rates 9 to 11 per second | plate, camera, devices |

Leaving is faster than arriving. The scene's easing depends on time, not on
frames, and starts from where the value is, so a second click never jumps.

## Parts

Each is one styled component in the app's `ui` layer, over its nsh base element.

Everything that can be pressed shows the pointing hand, and a disabled one the
arrow. nsh's Design Guides keep the arrow on controls; here the hand wins. A
picked tag shows a tick in its color where its dot was.

- **Button**: `primary` (coral with a 3 px lower edge that sinks when
  pressed), `soft`, `quiet`, `danger`. Sizes: normal, icon.
- **Segmented control, tabs, rail, settings sections**: one background
  that slides to the chosen item. Never one background per item.
- **Popup**: one component for every choice and every menu. It opens 8 px from
  its trigger, unfolds from that edge (rotateX -38° to 0, with perspective
  700), and flips above when there's no room. The current choice has a tick and
  heavier type; menus have icons. Arrow keys, Home, End, typing a first letter,
  Enter, Escape and a click outside all work, and focus goes back to the
  trigger (from a session's toolbar, on to the remote screen). System
  dropdowns are not used.
- **Field**: 48 high, label above, one error line below.
- **Code field**: six boxes. Typing moves on, Backspace moves back, pasting
  fills all six, and the sixth digit submits. The cursor stays in the
  boxes: after a request, an error or a press on empty space it is back there.
- **Card, toast, badge, progress, switch, dialog.**

## Screens

| Screen | What is on it | Replaces (GPUI) |
|---|---|---|
| Home | remote ID and Connect, your ID and one-time password, the scene or the list, the chosen computer's card | `ui/home.rs` |
| Sessions | open sessions as a deck: the front one is flat, the others stand beside it at an angle | tab bar in `ui/remote.rs` |
| Remote session | the remote screen and its toolbar, always flat; chat, quality, displays, recording | `ui/remote.rs` |
| Files | two panes leaning slightly toward each other until one is used; the transfer list below | `ui/files.rs` |
| Incoming | who asks, the permissions, Accept or Dismiss | `ui/cm.rs` |
| Settings | General, Security, Network, Display, Account, Updates, About; everything the current sections have | `ui/home.rs` |
| Sign in | email and code on two sides of one card, over the plate behind a veil; password and single sign-on below | login dialog in `ui/home.rs` |
| Terminal, Tunnels, Recordings | flat content in the same panels | `ui/terminal.rs`, `ui/tunnels.rs`, `ui/recordings.rs` |

In a session the keyboard belongs to the other computer. A press on the
toolbar leaves it there, and it is back after a menu, a dialog or anything
done on the toolbar; the chat box keeps it while it is what was typed in, until
Escape there. Tab walks the toolbar, which keeps the keyboard until something is
used or Escape.

Default window 1120 × 720, smallest 880 × 560. Below 1000 wide or 660 high the
card's actions show icons only. Below 820 wide the rail moves to the bottom.

What an organization hides (`hide-*`, `disable-*`) leaves the rail, the tabs,
the sections and the menus, at once; if it was being looked at, the window goes
Home, or to the first tab or section there is. A custom client for incoming
sessions only has its ID and password, in the middle, with no Sessions or Files;
one for outgoing sessions only has no ID and password, and no Incoming. Where
the settings are closed, the account stays on the rail and says so when pressed.

### Sign in by email

> **Sign in by email**
> Enter the code we send you. A new email creates an account automatically. No
> password to remember.

1. An address and **Send code**.
2. The card turns over: "Check your email", six boxes, **Sign in**, "Send a new
   code" (after 30 seconds) and "Use another address".
3. An account with an authenticator app is asked for that code next.

The server decides whether it is offered (`ToServer::SignInOptions`). When it
doesn't make accounts for everyone, the text says so: "Enter the code we send
you. No password to remember."

## Motion inventory

| Change | Motion | With reduced motion |
|---|---|---|
| Press a primary button | sinks 3 px onto its edge, `instant` | color only |
| Hover any control | wash, `instant` | same |
| Rail, tabs, segments, settings section | one background slides, `base` | jumps |
| Tab on Home (Recent, Favorites, ...) | computers that stay travel to their new place, others grow or shrink, scene easing | jumps |
| Pick a computer | the plate turns the short way, the ring under it moves, its card's content cross-fades and the card changes height, `base` | jumps |
| Drag the plate | follows the pointer 1:1; released, it keeps the speed and settles in front of the nearest computer | settles at once |
| Orbit / List | the scene tilts back while the list folds up, `slow` | cross-fade |
| Change view | old view fades out, the new panel turns in from 9°, camera eases to that view's place, `slow` | instant |
| Open a popup | unfolds from its trigger, `fast`; leaves in `instant` | instant |
| Send code | the card turns over, `flip` | cross-fade |
| Wrong code | the boxes shake once by 6 px and clear | the error text only |
| Bring a session to the front | the deck shifts and the chosen one turns flat, `slow` | instant |
| Use a file pane | it turns flat, `slow` | always flat |
| Transfer progress | the bar follows the value, no easing | same |
| Remote screen, terminal output | no motion: they show another computer live | same |

## Languages

English and Vietnamese are the two that every new screen must have before it is
done, and both are checked on screen, because Vietnamese runs about a third
longer. The other fourteen languages in `crates/orbitdesk/src/i18n/` are kept.
Text is never cut to fit: the layout wraps or gives it room.
