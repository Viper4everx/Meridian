# Visual pass (decision D29)

The four upgrades you approved in D29, applied to every screen at once,
plus the visual gaps that were left for this pass.

## Part 1: Inter, depth and richer highlights (one shared style)

- **Inter** becomes the default interface font for everyone who hasn't
  chosen another in Appearance Studio (DejaVu, Noto and Atkinson stay
  choosable).
- **Depth on panels**: menus, panels, the drawer, cards and dialogs get a
  slight top-to-bottom shading (a touch lighter at the top) and a faint
  accent glow along the top edge.
- **Richer highlights**: hover and selection are tinted with the accent
  instead of grey; buttons get a gentle accent glow on hover; the selected
  row keeps its 2 px accent bar.
- All of it lives in the shared style (`meridian_shell::style`), so the top
  bar's panels, the drawer, Search, the switcher, Nexus, Messages and our
  apps change together. Only solid colours are used where a screen redraws
  often (the software-drawing lesson from Milestone 13).

## Part 2: smooth motion (drawn by the compositor)

- Menus, panels, the drawer, Search and notification cards **fade in and
  slide 8 px** into place over about **0.15 s** when they open (an
  ease-out curve; the clock starts at their first picture).
- Not in this pass: fading out on close (the program's picture is gone by
  then) and windows fading in (their frame and shadow are drawn
  separately); listed in known gaps.
- Done once in the compositor for every surface, so every program gets the
  same motion without its own code.
- **Settings → Display → Reduce motion** turns it all off (my choice of
  place; off by default).

## Part 3: shadows

- Menus, panels, the drawer and dialogs get a soft shadow, drawn the same
  way as the window shadows (the compositor's shader), so the software
  drawing problem from Milestone 2 can't come back.
- The remote-help request dialog gets its dimmed background back.

## Part 4: the other gaps marked for this pass

- After changing the scaling, open windows are moved and resized to fit
  the screen.
- The Meridian icon theme's file icons get their type written on the badge.
- Image Viewer plays animated GIFs.

## Tests

The style helpers (colours, shading, glow), the motion timing curve and
Reduce motion, the shadow geometry, windows fitting after scaling; then
every screen photographed in the VM, before and after.
