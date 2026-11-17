# Building the ISO

The ISO is built by Debian's own tool, `live-build`, driven by our Rust helper
(`cargo xtask`). live-build only runs on Debian, so on Fedora or macOS you
build inside a **Debian 13 container**. A container is a sealed box with its
own small Debian inside; it does not change your computer's system.

Nothing here has to be installed without your say. The only thing needed on
your computer is a container program (Podman on Fedora, already included in
Fedora Workstation).

## What you need

- About **15 GB** of free disk space.
- An internet connection (the build downloads about 1 GB of Debian packages).
- 20 to 40 minutes for the first build.

## Fedora

1. Open a terminal in the project folder.

2. Start a Debian 13 container with the project folder visible inside it:

   ```bash
   sudo podman run --rm -it --privileged -v "$PWD":/work:Z -w /work debian:trixie bash
   ```

   `--privileged` is needed because building a system image mounts disk images
   and creates device files. `sudo` is needed for the same reason. `--rm`
   throws the container away when you leave it; your project folder is kept.

3. Inside the container, install the build tools (this is inside the
   container, not on your Fedora system):

   ```bash
   apt update
   ```

   ```bash
   apt install -y live-build apt-utils curl build-essential ca-certificates
   ```

   ```bash
   curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
   ```

   ```bash
   . "$HOME/.cargo/env"
   ```

4. Check the settings files, then build:

   ```bash
   cargo xtask check
   ```

   ```bash
   cargo xtask iso --milestone 1
   ```

5. When it finishes it prints the ISO's location, size and checksum. The files
   are in the `out/` folder of the project:

   ```
   out/distro-name-YYYYMMDD-milestone-1-amd64.iso
   out/distro-name-YYYYMMDD-milestone-1-amd64.iso.sha256
   ```

6. Type `exit` to leave the container.

## macOS

Building on a Mac means running that same Debian container through Podman
Desktop or Docker Desktop, both of which you would have to install. On an
Apple Silicon Mac the build runs under emulation and is several times slower.
I recommend building on Fedora and using the Mac only to write USB sticks.

## Renaming the operating system

Change the two lines in `image/branding.toml` and build again. Nothing else
needs editing. `cargo xtask check` refuses to continue if any template spells
the name out instead of reading it from that file.

## How the build works

1. `cargo xtask` reads `image/branding.toml`, `image/image.toml` and
   `theme/tokens.toml`.
2. It copies the templates in `image/live-build/` to `build/config/`, filling
   in markers such as `@DISTRO_NAME@` and `@C_ACCENT@`.
3. It generates the wallpaper and boot-menu pictures from the token colors.
4. It compiles the persistence helper and adds it.
5. It runs `lb config` and `lb build` (live-build), which downloads Debian,
   assembles the system, and writes the ISO.
6. It renames the ISO and writes the SHA-256 checksum file.

`build/` and `out/` are not stored in Git.
