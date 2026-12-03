# The new look (decisions D53, D54, D55)

Inspired by Omarchy's out-of-the-box look, built from your palettes.

| Part | What | Status |
| :-- | :-- | :-- |
| 1 | Five themes: **Ember, Dusk, Mist** (light), **Cipher, Jade** (`theme/tokens.toml`), contrast-checked; existing themes kept | Done |
| 2 | A matched wallpaper for each (`xtask/src/wallpapers.rs`, a shared "layered" drawing in each theme's colours); choosing one of these themes also switches to its wallpaper, unless you chose a picture of your own | Done |
| 3 | Whole-system themes: the terminal (foot) takes the theme's colours (`~/.config/foot/foot.ini`, written by Appearance Studio; a file you wrote yourself is left alone) | Done |
| 4 | Gaps: snapped windows now get the same 8-point gap as arranged windows, around and between them; the thin outline on the active window already uses the theme's accent | Done |
| — | Top bar: unchanged in design (D53). It takes the theme's colours, as before | — |

Screenshots: `screenshots/new-look/` (wallpapers, Dusk, gaps, Mist).

## Found and fixed while testing

- Saving several settings at once could lose one (Appearance Studio saves
  the theme, the dark/light theme, the wallpaper and the mode together):
  saves now take turns.
- The terminal was first given the interface font, which spaces letters
  unevenly; it keeps its own fixed-width font.

## Not yet

- Terminals that are open keep their colours until they are opened again.
- Auto (light by day, dark at night) changes the look but doesn't rewrite
  the terminal's colours.

## In an ISO (2026-12-03)

`out/new-look/amana-20261203-milestone-17-amd64.iso`, SHA-256
`3db8b800c0ed1ce289cde629452b1f490d6e5aa9aa8e21f272807c3ba71ce466`
(Milestone 17 plus the new look and the fixes found since). Checked:
Appearance Studio without the name heading and with the five new theme
cards; Jade applied everywhere (green outline, terminal colours, wallpaper);
Contacts without its heading; snapped windows with gaps; starts in legacy
BIOS, UEFI and UEFI with Secure Boot. Screenshots `nl-05`, `nl-06`.
