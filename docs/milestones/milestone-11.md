# Milestone 11 write-up: Nexus, Share in Messages, Gallery and Image Viewer

Date: 2026-11-24. ISO: `distro-name-20261124-milestone-11-amd64.iso`.
SHA-256: `dc9c2e025d25327569e35510db5921cdb5aef18523187c857a0e09e27cfae1ac` (1.23 GB).

## What works

- **Nexus, Meridian's own place for files**, as a normal window (your
  answer, D35), opened from **Nexus** in the desktop menu, folders in Search,
  and any program asking to open a folder.
  - **Sidebar (your layout):** Home (Documents, Gallery, Music,
    Downloads), Shared Drives (Google Drive, Box, Dropbox, your NAS drives,
    Connect a drive…), Storage Devices, and Trash at the bottom.
  - **Icon and list views**; the blueprint's purple folders and white
    pages with a coloured badge naming the type (XLSX, DOCX, PDF…); real
    thumbnails for pictures, shared with other programs.
  - **Right-click:** Cut, Copy, Paste, Rename, Delete; Open on desktop
    (with each desktop's window count); Share in Messages; Properties.
  - **Trash** that other programs share: Put back, Delete permanently,
    Empty Trash (with a question first).
  - Clickable folder path at the bottom; "Managed by IT" on organization
    computers only; keyboard: arrows, Enter, F2, Delete, Ctrl+C/X/V/A,
    Backspace; right-to-left mirroring; the sidebar folds away when narrow.
  - On organization computers, files created, renamed, moved, deleted and
    shared are recorded in the audit log.
- **Share in Messages** (organization computers): the file, its label
  (Internal, Confidential, Restricted) and department; the current
  conversation preselected, recent conversations, and a search; people and
  conversations not allowed are greyed out **with the reason** and **Ask
  for exception**; View only or Can edit for people without access;
  Restricted files can't be shared, and the sheet says why. The rules live
  in one place (`meridian-access`) with tests, against a made-up directory.
  The file card appears in conversations once Messages exists (12).
- **Gallery:** the Pictures folder as a photo grid with large thumbnails.
- **Image Viewer, our own (your answer):** next and previous (arrow keys
  or buttons), Fit or 100 % with zoom, full screen (double-click or F11).
  Pictures open in it everywhere. Its tile colour is fuchsia (#C026D3), my
  choice: please check.
- **Shared Drives:** connect a NAS for real (SMB or NFS) with address,
  user name and password, "Remember" optional; Disconnect and Forget.
  Google Drive, Box and Dropbox connect with Settings (14).
- **Storage Devices:** USB sticks, memory cards and portable drives appear
  when plugged in, open with a click, and have **Eject**. IT's USB rule
  (read-only or blocked) is followed; plugging in and removing are
  recorded on organization computers.
- **Meridian's Open and Save windows** for apps (your answer): Nexus with
  Open or Save buttons. Appearance Studio's picture and icon-pack folder
  use it.

## Tested

In virtual machines (BIOS, UEFI and Secure Boot), with 23 screenshots; six
problems found and fixed. Details in `docs/testing.md`, Milestone 11.
Not tested: connecting to a real NAS successfully (no NAS here; the error
messages are tested) and Brave using the Open and Save windows.

## Your answers this milestone

- D35: Nexus is a normal window; our own Image Viewer; Nexus's Open and Save
  windows; your sidebar (Home, Shared Drives, Storage Devices, Trash); NAS
  drives connect for real; storage devices with IT's rule.

## Please check (my choices)

- Image Viewer's fuchsia tile.
- Share in Messages is only on organization computers (they have a
  directory).
- With island top bars, the right side is three islands (from Milestone
  10's changes).

## What does not exist yet

See `docs/known-gaps.md`, Milestone 11.
