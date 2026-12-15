# Dead keys on Wayland

> Since GTK 4.20, GTK on Wayland does not compose dead keys. With no input method running, as in KDE Plasma by default, "não" comes out "nao". Desk composes them itself, in the document and in the text fields (D-041, B-111).

Tags: input, keyboard, wayland, gtk, kde
Updated: 2026-12-14

## What we know

- GTK picks its input method in this order: `GTK_IM_MODULE`, the setting
  `gtk-im-module`, then the first module that fits the display. On
  Wayland with text-input-v3, which KDE Plasma, GNOME and Sway all offer,
  that is the module `wayland`.
- From GTK 4.20 the module `wayland` turns a key into text only when it
  is a printable letter. A dead key or Compose goes on to the widget as
  an ordinary key. GTK expects an input method such as IBus or Fcitx to
  compose. GNOME always runs IBus. KDE Plasma runs none until the user
  picks one under Keyboard > Virtual Keyboard.
- The Flatpak does not avoid it: the runtime GNOME 51 has GTK 4.24.
- A plain `GtkTextView` shows the same fault, so a report of lost
  accents on KDE is not a fault of one widget of Desk.
- Desk keeps the input method first. A dead key that it leaves goes to
  a `GtkIMContextSimple`, which composes it as GTK did before 4.20. The
  document does it in `connect_keyboard` of
  `crates/desk-ui/src/editing.rs`; every window does it for its text
  fields in `crates/desk-ui/src/compose.rs`, from the dead keys that
  bubble up to the window unhandled.
- A field shows no pending accent while a sequence is open: the letter
  appears with its accent when the sequence ends.
- On X11 the module `simple` composes, so the fault does not show under
  Xvfb. `tests/ui/wayland.py` reproduces it with Sway without a screen
  and wtype, which sends the dead keys through a virtual keyboard.
- xdotool cannot test dead keys under Xvfb: it maps a key that the map
  lacks on a spare keycode and takes it away before a slow app reads it,
  so the app gets a key without a symbol.

## Why it is so

The change of GTK 4.20; the answer of Desk is D-041 (W065), and B-111
for the fields.

## Related

- [Glossary](glossary.md)
