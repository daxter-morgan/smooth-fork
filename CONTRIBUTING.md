# Changing Smooth

Start with [docs/DESIGN.md](docs/DESIGN.md); it is short and says which rules must hold.

## Building

[Rust](https://rustup.rs) and the Visual Studio C++ build tools are all that is needed.

```
cargo build -p smooth-shell --profile fast     builds in seconds, runs like the release
target\fast\smooth.exe --try                   beside your taskbar, no keys taken
```

Please use `--try` while working. If you do hide the taskbar and something goes wrong, `smooth --restore` brings it back.

## Before you send a change

```
cargo fmt --all
cargo clippy --workspace --all-targets
cargo test --workspace
```

- Logic belongs in `core`, with a test. A bug that can be tested gets a test that failed before the fix.
- A change to a view comes with a picture: `smooth --render home out.png`, dark and light, and once with `pl`, since Polish texts are longer.
- Nothing may run while nothing happens. After a change to timers or animations, look at the processor time of an idle copy.
- Anything near the taskbar must survive `taskkill /F` at any moment.
- `unsafe` stays in `platform`, `compose` and the few window files of `shell`, close to the call that needs it.
- Texts of the interface go through `tr("…")`. English is the key; Polish is in `crates/core/src/pl.txt`, one line each. Another language is
  one more such file.
- New dependencies need a reason. There are few on purpose.

## Making a release

1. Raise the version in `Cargo.toml`, and run `cargo check` so that `Cargo.lock` follows.
2. Commit, and push to `main`.

[The workflow](.github/workflows/release.yml) sees that this version has no release yet. It tests, builds, tries the installer, and publishes
the release with its tag: `1.0.0` becomes `V1.0`, `1.0.1` becomes `V1.0.1`. A push that leaves the version alone releases nothing.

The text of the release is made of the messages of all commits since the last one: the first line of each, and what is written below it. So write
them for those who use Smooth: what they will notice, in plain words.

To take a release back, delete it on GitHub and publish a higher number: the installer does not go back to a lower one.

To make an installer by hand, build the program first and then what carries it:

```
cargo build --release -p smooth-shell
$env:SMOOTH_PAYLOAD = "$PWD\target\release\smooth.exe"; cargo build --release -p smooth-setup
target\release\smooth-setup.exe --check
```

## Reporting a problem

Say which build of Windows you have (`winver`), how many screens and at what scaling, and whether it also happens with `--try`. If Smooth ended by itself,
add the newest `crash ….txt` and `smooth.log` from `%LOCALAPPDATA%\Smooth\logs` (*Settings → About → When something goes wrong*).

Keep the `smooth.pdb` that was built with a program: with it next to `smooth.exe`, reports name functions and lines. Without it they have places such as
`smooth.exe+0x1234`, which only the `smooth.pdb` of that very build can explain.

What is logged goes through `platform/log.rs`. It says what happened, never with what: these files are made to be shown to others.

## Licence

Contributions to `motion`, `shapes` and `compose` are under MIT or Apache-2.0, at the choice of whoever uses them; everything else is under GPL-3.0.
