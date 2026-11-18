# Milestone 4 write-up: Top bar

Date: 2026-11-18. ISO: `distro-name-20261118-milestone-4-amd64.iso`.
SHA-256: `902881c071aa485ad0267e808cb9faa996ad24432aabdf1f119485d1c4231962`.

## What works

- **The top bar:** 32 px, translucent black, everything on it white.
  - **Left:** desktop pills. The current desktop is a white pill with dark
    text. Click a pill to switch. A pill pulses when a window arrives on its
    desktop.
  - **Center:** nothing, as the blueprint says.
  - **Right:** Messages, Search, Screenshot, a thin divider, network, sound,
    battery with percentage, and the clock.
- **Live status:** the network symbol shows Wi-Fi strength, a cable, or
  offline; the speaker shows the volume or a cross when muted; the battery
  fills to its level and shows a bolt when charging; the clock follows the
  computer's time zone and language.
- **Windows respect the bar:** maximized and snapped windows stop below it.
- **Right-to-left languages:** the whole bar mirrors.
- **Live mode:** a card in the bottom-right corner (your choice) says
  "You are trying Distro Name", with Install and Close. Install opens the
  installer.
- **Meridian's first interface symbols,** drawn to the blueprint's rules.
  The icon sheet is `docs/screenshots/milestone-4/06-icon-sheet.png`.
- **Sound now works at all:** the ISO gained PipeWire (sound) and UPower
  (battery status).
- The number of desktops now comes from the settings (`desktops.count`).

## What does not exist yet

See `docs/known-gaps.md`, Milestone 4. The main ones:

- Clicking Messages, Search, Screenshot, network, sound, battery or the
  clock does nothing yet. Their panels and tools are Milestones 9 and 12.
- The symbols are mine, not the prototype's. They will be replaced when it
  arrives.
- Pills cannot pulse in normal use until windows can be sent to another
  desktop (Milestone 6).
- One bar, on one screen; no background blur (nothing passes behind the bar
  yet).
- Screen readers cannot read the bar (iced has no accessibility support).

## Choices I made where the blueprint is silent

Listed in decision D18 and known gaps; tell me if any is wrong:

- No battery symbol on computers without a battery.
- The speaker symbol always shows; it hides only if the sound service is not running (PipeWire provides a silent stand-in output on computers without sound hardware).
- A cable symbol when connected by cable (the blueprint only names Wi-Fi).
- The clock reads `Tue 18 Nov 14:05`, 24-hour.
- Pills that are not current: white number on a faint white pill.
- Symbols are 18 px on the 32 px bar.

## Waiting for your answer

Still open: the prototype file, a GitHub repository to push to, and the
questions in `docs/open-questions.md`.
