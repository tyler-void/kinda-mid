---
id: "01MA4JSYF8PNJH8R7VD0WSV727"
kind: "decision"
summary: "the project is kinda-mid, no longer an OpenMeters fork; OpenMeters stays credited and its settings carry over"
provenance:
  origin: "contemporaneous"
  date: "2026-12-18"
paths:
  - "Cargo.toml"
  - "README.md"
  - "src/persistence/store.rs"
  - "src/ui/app/windowing.rs"
  - "misc/"
  - "packaging/"
  - "src/infra/"
rejected:
  - "keeping the openmeters name: the owner's taste diverged (lava lamp, strings, Easy Effects spectrum) and they detached the fork"
  - "keeping the openmeters config folder: two apps with different keys would fight over one settings.json"
  - "moving (not copying) the old settings: an installed OpenMeters would lose its configuration"
---

On 2026-12-18 the owner detached the GitHub fork and named the project **kinda-mid** ("ours now"). Everything user-visible says kinda-mid: the crate and binary (`kinda-mid`, log target `kinda_mid`), the Wayland app-id (`kinda-mid`, which window rules and the owner's follower script match), window titles, PipeWire node and app names, the desktop entry and icon, packaging and CI. The version restarts at 0.1.0.

Settings move to `$XDG_CONFIG_HOME/kinda-mid/`. On the first start `adopt_openmeters_config` copies `~/.config/openmeters/` there if kinda-mid has no folder yet; it never overwrites and never deletes the original.

Credit is not optional: OpenMeters is GPL-3.0-or-later by Maika Namuo. Every source file keeps its SPDX line and original copyright notice; the README says plainly that the meters are OpenMeters' work and keeps OpenMeters' full credits list; `packaging/copyright` lists both copyright holders. Don't drop any of these in a cleanup.
