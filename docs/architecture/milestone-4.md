# Milestone 4 architecture: Top bar

The "Architect phase" record for Milestone 4, written before the code.

## What people see

A 32 px bar across the top of the screen, translucent black
(`#0A0B10` at 58 %, from `theme/tokens.toml`), everything on it white:

```
[1][2][3]                                   ✉  🔍  📷  │  Wi-Fi  Sound  Battery 87%  Tue 18 Nov 14:05
```

(The symbols are drawn for Meridian; the characters above only show where
they go.)

- **Left:** one pill per desktop. The current desktop is a white pill with
  dark text; the others show their number in white. Clicking a pill switches
  to that desktop. When a window arrives on a desktop (sent there), its pill
  pulses briefly.
- **Center:** nothing.
- **Right, aligned to the right edge:** Messages, Search, Screenshot, a thin
  divider, Wi-Fi, Sound, Battery with percentage, Clock.
- Maximized and snapped windows stop below the bar (it reserves its 32 px).
- **Right-to-left languages:** the whole bar mirrors: pills on the right,
  the status group on the left, in mirrored order.
- **Live mode only:** a card in the bottom-right corner (your answer to A9):
  "You are trying Distro Name. Nothing you do is saved to this computer."
  with **Install** and **Close**. Close hides it until the next start.

What the icons do when clicked: the pills switch desktops. Messages, Search,
Screenshot, Wi-Fi, Sound, Battery and Clock open their panels and tools in
Milestones 9 and 12; until then clicking them does nothing.

## Live status

| Item | Shows | Comes from |
| :-- | :-- | :-- |
| Wi-Fi | Wi-Fi with signal strength (0-3 arcs); a cable symbol when connected by cable; a crossed symbol when offline | NetworkManager, over D-Bus, checked every 5 s |
| Sound | Speaker with 0-3 waves by volume; crossed when muted (hidden only if the sound service is not running) | PipeWire (`wpctl get-volume`), checked every 2 s |
| Battery | Battery outline filled to the level, percentage beside it; a charging mark when plugged in. **Hidden on computers without a battery** | UPower, over D-Bus, checked every 30 s |
| Clock | `Tue 18 Nov 14:05` in the computer's time zone, 24-hour | the system clock (`date`), updated on the minute |
| Messages | the symbol; the red unread badge arrives with Messages (Milestone 12) | — |

PipeWire (sound) and UPower (battery) are added to the ISO: standard
Debian packages, not tied to any desktop (decision D18).

## The pieces

```
meridian-comp (compositor)
  └─ D-Bus, session bus: org.meridian.Compositor
       /org/meridian/Desktops   interface org.meridian.Desktops1
         Current (u8), Count (u8)         properties
         Switch(desktop: u8)              method
         Changed(current: u8, count: u8)  signal
         WindowArrived(desktop: u8)       signal (the pill pulses)

meridian-shell bar          the top bar (systemd user service, always on)
meridian-shell live-notice  the live card (user service, live mode only)
```

### Why D-Bus between the compositor and the bar

The standard Wayland way (the `ext-workspace` protocol) is not available in
Smithay 0.7 or in iced's layer-shell library. D-Bus is already used by every
other Meridian part, works from both sides today, and can be swapped for the
Wayland protocol later without changing the bar's look. Like the sleep
watch, the compositor's D-Bus side runs on its own thread and talks to the
main loop through a mailbox, so the screen never waits on it.

## Crates

| Crate | Job |
| :-- | :-- |
| `meridian-shell` (new, `crates/shell/`) | The bar and the live card, in iced on `iced_layershell`. One program, two modes, like `meridian-greeter`. |
| `meridian-comp` | Adds the `Desktops1` D-Bus service. |
| `third_party/softbuffer` | A copy of `softbuffer` 0.4.8 with one change, so iced surfaces can be see-through (below). |

### `meridian-shell` modules

```text
main.rs        bar | live-notice
bar.rs         the bar: layout, pills, right group, messages from status
pills.rs       pure logic: which pill is current, pulse timing (tested)
status/        live status sources, each a small async task
  network.rs   NetworkManager → NetState { Wifi(strength 0..=3), Wired, Offline }
  sound.rs     wpctl output → SoundState { level 0..=3, muted } (parser tested)
  battery.rs   UPower → Option<BatteryState { percent, charging }>
  clock.rs     "Tue 18 Nov 14:05"; time until the next minute (tested)
symbols.rs     Meridian's interface symbols, drawn with tiny-skia on the
               24 × 24 grid, 1.7 px stroke, rounded ends and corners, in the
               text color; rendered at the exact pixel size needed
desktops.rs    D-Bus client of org.meridian.Desktops1
notice.rs      the live card
style.rs       colors and sizes from theme/tokens.toml
```

```rust
pub enum Symbol {
    Messages, Search, Camera,
    Wifi(u8), WifiOff, Wired,
    Speaker(u8), SpeakerMuted,
    Battery { percent: u8, charging: bool },
    Close,
}
pub fn render(symbol: Symbol, px: u32, color: Color) -> iced::widget::image::Handle;
```

### Symbols: drawn here, not taken from a set

The blueprint says to export the prototype's SVGs. The prototype has not
arrived, so these are drawn by hand to the blueprint's rules (24 × 24 grid,
1.7 px stroke, rounded ends and corners, one color) and **will be replaced by
the prototype's when it arrives**. No stock icon set is used.

## See-through surfaces (decision D18)

iced draws on the processor (the tiny-skia renderer, chosen in Milestone 2
for older laptops) and hands pictures to the screen through `softbuffer`.
`softbuffer` 0.4.8 declares every picture fully opaque (`Xrgb8888`), so a
translucent bar would show black. The pixels iced writes already contain
correct transparency, in exactly the layout of the see-through format
(`Argb8888`, premultiplied). A copy of `softbuffer` with that one word
changed is kept in `third_party/softbuffer` and used through Cargo's
`[patch]` mechanism. When `softbuffer` gains transparency upstream, the copy
is removed.

**Background blur:** the blueprint asks for blur behind the bar. With the bar
reserving its space, the only thing ever behind it is the wallpaper, a very
soft gradient that blur would not change. Blur is built when something can
pass behind the bar (full-screen apps revealing it, Milestone 9); listed in
known gaps.

## Tests

- Pills: current pill follows the compositor; clicking asks for the right
  desktop; pulse starts on `WindowArrived` and ends after its time; count
  changes add and remove pills.
- Sound: `wpctl` output parsing (`Volume: 0.40`, `Volume: 0.40 [MUTED]`,
  garbage) and level steps.
- Network and battery: state mapping from the D-Bus values.
- Clock: formatting and the wait until the next minute.
- Symbols: every symbol renders at 16, 24, 32 and 48 px, draws something,
  and uses only the requested color.
- RTL: the bar's item order mirrors.
