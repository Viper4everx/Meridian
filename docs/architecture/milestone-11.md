# Milestone 11 architecture: Nexus, the share sheet, Gallery and Image Viewer

The "Architect phase" record for Milestone 11 (blueprint section 6 and the
Image Viewer in section 1), written before the code, with your answers of
2026-11-23 (decision D35). Built in five parts, each tested before the next.

## Part 1: Nexus, Meridian's own file browser

- **A normal window (your answer):** it moves, resizes, snaps and shows in
  the window switcher like any other, with Meridian's title bar. It is
  part of the desktop, not an app: it is not listed in the drawer, and opens
  from **Show Nexus** (desktop menu), the **Nexus** entry in the app menu,
  folders in Search, and custom shortcuts to a folder. One Nexus program runs
  per person; asking again opens a new Nexus window or brings the existing one
  forward. Built in Rust as `meridian-nexus`, part of the meridian-shell
  package.
- **Sidebar (your answer):**
  - **Home:** Documents, Gallery (the Pictures folder), Music, Downloads.
  - **Shared Drives:** Google Drive, Box, Dropbox (connect later) and your
    NAS drives, with "Connect a drive…".
  - **Storage Devices:** USB sticks, memory cards, portable drives, MP3
    players, while plugged in.
  - **Trash** at the bottom.
  - The blueprint's "Shared with me" and "Official templates" are left out
    (your answer).
- **Icon and list views**, switched with two buttons; modern filled folder
  icons, file icons labelled by type (XLSX, DOCX, PPTX, PDF, …), and real
  thumbnails for pictures (made once and kept in the standard thumbnail
  folder, `~/.cache/thumbnails`, so other programs can use them too).
- **Right-click a file or folder:** an icon row Cut, Copy, Paste, Rename,
  Delete; then **Open on desktop** (a submenu of desktops with their window
  counts) and **Share in Messages**; then **Properties**.
- **Delete** moves to Trash (the standard Linux trash, so other programs see
  it too); emptying Trash is permanent, with a question first. On
  organization computers permanent deletions are recorded.
- A **clickable folder path** (breadcrumbs) along the bottom.
- **"Managed by IT"** note at the bottom on organization computers only.
- Keyboard: arrows move the selection, Enter opens, F2 renames, Delete
  deletes, Ctrl+C/X/V, Backspace goes up a folder. Right-to-left mirroring;
  minimum window size with the sidebar folding into a button when narrow.
- Opening a file uses the app chosen for its type (as the drawer already
  does); on organization computers the file name is now recorded with "app
  opened" (a known gap from Milestone 3).

## Part 2: Share in Messages and the access rules

- **The rules live in one place**, a small Rust library with tests, and use
  a **mock directory** (people, departments, directors, conversations,
  and each shared file's sensitivity label and owning department):
  - **Internal:** anyone in the organization.
  - **Confidential:** the owning department plus directors.
  - **Restricted:** nobody; the sheet explains why.
  - **Announcements** channels can't receive files.
- **The sheet:** the file, its label and department; the current
  conversation preselected, recent conversations, and a search over the
  directory. People and conversations who aren't allowed are **greyed out
  with the reason** ("Confidential: Budget department only") and an **Ask
  for exception** link (a request to the file's owner, kept in the mock
  backend). For someone without access: **View only** or **Can edit**, for
  this file only.
- **Sending** goes to the mock Messages backend as a file card (icon,
  name, label) that points at the original, not a copy. The card is shown
  once the Messages window exists (Milestone 12).
- Personal computers have no directory: Share in Messages is greyed out
  with "Messages comes with Milestone 12" until then.

## Part 3: Gallery and Image Viewer

- **Gallery** is the Pictures folder shown as a grid of large thumbnails.
- **Image Viewer, our own in Rust (your answer):** `meridian-image-viewer`
  in meridian-apps. Opens PNG, JPEG, GIF, WebP and BMP; next and previous
  with the arrow keys and on-screen buttons, through the pictures in the
  same folder; fit to window, zoom, and full screen. Meridian's themes and
  right-to-left like every Meridian window.

## Part 4: Shared Drives and Storage Devices

- **NAS drives, for real (your answer):** "Connect a drive…" asks for the
  address (`\\nas\photos`, `smb://nas.local/photos` or `nas:/export`),
  user name and password. Windows-style shares (SMB, what almost every NAS
  offers) and NFS. The system service connects it (the person must be
  signed in at the computer; polkit decides) into a folder only they can
  open, and it appears under Shared Drives. The password is kept only if
  "Remember" is ticked, in a file only that person can read; it is never
  logged. Disconnect from the right-click menu. Needs `cifs-utils` and
  `nfs-common` in the image (your answer).
- **Google Drive, Box, Dropbox:** listed, and open a page saying they
  connect once accounts arrive with Settings (Milestone 14).
- **Storage Devices (your answer):** appear when plugged in and open with a
  click, with an **Eject** button so they're safe to unplug. Uses udisks2,
  the standard Linux drive service (not part of GNOME). On organization
  computers **IT's USB rule** applies: read-only or blocked, with a note
  saying so; plugging in and ejecting are recorded.

## Part 5: Meridian's own Open and Save windows

- **Your answer:** apps that ask the desktop for an Open or Save window
  (Brave, and any app using the standard "portal") get Nexus in a chooser
  mode: the same sidebar and folders, with Open or Save buttons and a name
  field for Save.
- Appearance Studio's "Use my own picture" and icon-pack folder use it
  instead of typed paths.

## Tests

Every access rule and its reason text; trash moves and restores; file type
labels; thumbnail names follow the standard; drive addresses are read
correctly and nothing unsafe reaches the mount command; IT's USB rule;
breadcrumbs; the narrow layout.
