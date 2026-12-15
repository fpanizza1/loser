# Loser

A calorie and weight tracker for Android, built with [Rune](https://github.com/anomalyco/rune).
It is meant to be quick: open it, log, close it.

- Calories left for the day, with protein, carbs and fat
- Food and exercise entries, and meals made from foods
- Barcode scanning, and reading nutrition labels with your own AI provider key (Anthropic,
  OpenAI, Google, DeepSeek, OpenRouter, or your own endpoint in `worker/`)
- More than 200 common foods built in, searchable in English and Spanish
- Weight log with a trend line, and a maintenance estimate that adapts to your data
- Steps from Health Connect, added to the day's calories, with a daily step goal
- A home-screen widget, and updates from inside the app
- Metric or imperial units, dark or light theme, CSV export

Everything stays on the phone. The only network calls are to the AI provider you set up (with
the label photo) and to GitHub, to check for updates.

## Install

Download the APK from [Releases](https://github.com/fpanizza1/loser/releases). Android 8.0 or
newer, arm64. Later versions install from the app: it checks for a new release at start and every
six hours, downloads it, checks its SHA-256 and hands it to the system installer.

## Build

Needs Rust with the `aarch64-linux-android` target, the Android SDK and NDK, and a JDK.

```sh
bash android/build.sh              # target/android/loser-arm64-v8a-release.apk
bash android/build.sh --install    # and install it over adb
cargo run                          # desktop preview
cargo test --lib
```

Release builds are signed with the key in `~/.loser/keystore.properties` (`storeFile`,
`storePassword`, `keyAlias`, `keyPassword`) when there is one, and with the debug key otherwise.
Android only installs an update signed with the same key as the installed app.

## Releasing

Bump `version` in `Cargo.toml` and `versionCode` / `versionName` in `android/build.gradle.kts`,
build, and publish a GitHub release tagged `v<version>` with the APK attached as
`loser-<version>-arm64.apk`. The app offers it to everyone on an older version.

## Layout

| Path | What |
|---|---|
| `src/lib.rs` | State, actions and `run()` |
| `src/view.rs`, `src/pages.rs`, `src/sheets.rs` | Home, pages and sheets |
| `src/data.rs` | Event log, foods, meals, settings, steps |
| `src/calc.rs` | Trend, targets, adaptive maintenance, step goal |
| `src/ai.rs`, `src/net.rs` | Label reading |
| `src/update.rs` | Update check, download and install |
| `src/android.rs`, `android/` | The Android side: scanner, camera, Health Connect, widget, installer |
| `tools/seed_foods.py` | Builds `assets/foods.json` |
| `worker/` | Optional Cloudflare Worker for label reading with a server-side key |
| `PLAN.md` | Design notes |

## License

The code is [MIT](LICENSE).

`assets/foods.json` contains information from [Open Food Facts](https://world.openfoodfacts.org),
which is made available under the [Open Database License](https://opendatacommons.org/licenses/odbl/1-0/)
(ODbL). The file is a derived database and is likewise available under the ODbL.
