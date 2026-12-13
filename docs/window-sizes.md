# Minimum window sizes

Every Meridian window gets a row here when it is built: its minimum width and
height, and the breakpoints at which its layout adapts.

## Rules that apply to every window (Milestone 2)

- **No window frame is ever smaller than 240 × 140 points**, whatever the app
  asks for. That leaves room for the title bar, its two buttons and a few
  words of title.
- An app's own declared minimum is respected and enforced while resizing:
  dragging an edge stops there; the opposite edge does not move.
- Snapping to half the screen is refused when half the screen is smaller than
  the window's minimum (no preview is shown, nothing changes on release).
- A window that cannot fit on the screen at all opens maximized.
- Long titles end with "…" on one line; they never wrap.

Tested in the virtual machine on 2026-11-17: dragging a Terminal's corner far
past its minimum stopped at 240 × 140 with the title and both buttons intact.

## Meridian's own windows

| Window | Minimum size | Breakpoints | Added in |
| :-- | :-- | :-- | :-- |
| Sign-in screen | full screen (card 380 points wide) | none needed: the card fits 1366 × 768 and smaller | 2 |
| Lock screen | full screen (card 380 points wide) | none needed | 2 |
| Administrator password prompt | full screen (card 420 points wide) | none needed | 2 |

## Milestone 5

| Surface | Size | Notes |
| :-- | :-- | :-- |
| All apps drawer | fixed 580 × 380 (rows 40 tall, icons 24) | Never resizes; the list scrolls inside. Fits a 1366 × 768 screen at 100 % with the top bar. |
| Battery indicator menu | 180 wide, height by content | Four rows at most. |

## Milestone 11

| Window | Minimum size | Breakpoints | Notes |
| :-- | :-- | :-- | :-- |
| Nexus | 420 × 360 | Below 760 wide the toolbar buttons show symbols without names; below 620 the sidebar folds into a button; the list view (a table with a header, D39) drops the Kind column below 760 and the Modified column below 560 | Icon view wraps to as many columns as fit |
| Messages drop-down | 560 × 360 | Opens at 640 × 460 (compact) or 900 × 640 (large, double-click the corner); dragging the bottom-left corner never goes below the minimum or off screen | Text wraps; the resize corner always stays visible |
| Messages window | 420 × 360 | Below 560 wide the sidebar and the conversation take turns (a back arrow returns to the list) | Text wraps; long names are cut at the edge of their row |
| Image Viewer | 360 × 280 | Full screen hides the toolbar | The picture always fits (or shows at actual size, scrollable) |

## Milestone 14

| Window | Minimum size | Breakpoints | Notes |
| :-- | :-- | :-- | :-- |
| Calculator | 300 × 440 (opens at 380 × 520) | Below 560 wide (820 in Scientific, D97) the tape takes turns with the keys | Keys grow with the window |
| Calendar | 420 × 560 | Below 760 wide the day panel moves under the month | Long event names wrap |
| Settings | 420 × 480 | Below 700 wide the page list and the page take turns ("‹ All settings" goes back) | Choices wrap onto more lines; pages scroll |

## Milestone 15

| Window | Minimum size | Breakpoints | Notes |
| :-- | :-- | :-- | :-- |
| App Center | 480 × 480 | Below 760 wide the search box moves under the tabs | App cards and category buttons wrap to as many columns as fit; screenshots scroll sideways |
