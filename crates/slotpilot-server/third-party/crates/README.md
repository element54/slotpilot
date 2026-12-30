# Licences of crates published without them

Some crates the service and the tray are linked with name their licence but
come from crates.io without its text. The texts are here, unchanged, each
folder one repository, taken at the commit the crate was published from (its
`.cargo_vcs_info.json`):

| Folder | Repository | Crates | Commit |
|---|---|---|---|
| `alloc-no-stdlib` | https://github.com/dropbox/rust-alloc-no-stdlib | alloc-stdlib 0.3.0 | `0a81fd6928` |
| `bluez-async` | https://github.com/bluez-rs/bluez-async | bluez-async 0.9.1, bluez-generated 0.4.0 | `092ff97df6`, `0162fe1f03` (the same files) |
| `gpiocdev` | https://github.com/warthog618/gpiocdev-rs | gpiocdev 0.8.0, gpiocdev-uapi 0.7.0 | `dabf4a6499` |
| `ioctl` | https://github.com/jmesmon/ioctl | ioctl-sys 0.8.0 | `3436b6ed45` |
| `jsonschema` | https://github.com/Stranger6667/jsonschema | jsonschema-regex 0.64.1, jsonschema-value 0.64.1 | `608a28be9c` |
| `simd` | https://github.com/Nugine/simd | uuid-simd 0.8.0, vsimd 0.8.0 | `d74c030d9d` |
| `objc2` | https://github.com/madsmtm/objc2 | block2, dispatch2 and the objc2 crates (macOS only) | see below |

objc2's repository had only `LICENSE.md` when these versions were published
(the same file at the commit of each), which names the licences without
their text. `LICENSE-MIT.txt`, `LICENSE-ZLIB.txt` and `LICENSE-APACHE.txt` are
those the project added later (commit `ee9a7ada21`).

`packages.json` says which files belong to which crate in which version. The
server's `build.rs` adds them to the crate's entry in the third-party
licences (`GET /api/about/licenses`). It takes them for that version only:
after an update of such a crate the tests in `src/about_api.rs` fail until
the files were compared with the repository at the new version and the version
in `packages.json` raised, or the entry dropped because the crate now brings
its licence.
