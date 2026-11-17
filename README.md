# Meridian on Debian

An operating system built on Debian 13 (trixie) with **Meridian**, its own
desktop environment written in Rust.

The operating system's name is not chosen yet. It is set in one place,
`image/branding.toml`, and is "Distro Name" until then.

| To… | Read |
| :-- | :-- |
| See the plan and milestones | [docs/plan.md](docs/plan.md) |
| Build the ISO | [docs/build.md](docs/build.md) |
| Put it on a USB stick and start a computer from it | [docs/usb.md](docs/usb.md) |
| Try it in a virtual machine | [docs/vm.md](docs/vm.md) |
| See test results | [docs/testing.md](docs/testing.md) |
| See why things were done a certain way | [docs/decisions.md](docs/decisions.md) |
| See what is missing or different | [docs/known-gaps.md](docs/known-gaps.md) |
| See open questions | [docs/open-questions.md](docs/open-questions.md) |

## Folders

```
image/      live-build templates, package lists, branding
system/     default settings and IT policy examples
theme/      design tokens
crates/     Rust crates (Meridian's components are added milestone by milestone)
xtask/      the build helper (`cargo xtask`)
docs/       documentation
reference/  the HTML prototype (not added yet)
```
