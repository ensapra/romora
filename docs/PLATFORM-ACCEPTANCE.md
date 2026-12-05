# Platform acceptance matrix

Romora shares the library, downloads, launch preparation, and save workflows across supported
platforms. The native `platform_info` command reports the platform and its capabilities. The
application selects storage, launch, app installation, and update services at their boundaries.

| Platform | Catalog/build | Storage | Launch/session | Updates | Device evidence |
| --- | --- | --- | --- | --- | --- |
| Windows x86_64 | `windows-x86_64`, CI Rust build | Native folder selection and moves | Native process exit | In-app updater | Manual install, update and play check required |
| Linux x86_64/aarch64 | `linux-*`, CI Rust build | Native folder selection and moves | Native process exit | In-app updater | Manual AppImage, update and play check required |
| macOS x86_64/aarch64 | `macos-*`, CI Rust/macOS packaging | Native folder selection and moves | Native process exit; process-group handling retained | In-app updater | Manual first launch, update and play check required; notarization is separate |
| Android | `android`, CI APK build | SAF library selection and imports, with app-managed games and saves defaults | External app intent. Returning to Romora leaves external exit and save state unconfirmed. Close the game before syncing from Saves | Android installer upgrade, subject to signing | Phone or handheld needed for SAF, launch and return, controller, and installer checks |
| iOS/unknown or unsupported desktop arch | `unsupported` | No relocation contract | Unavailable | Unavailable | Not supported |

## Required checks

Run `npm run check`, `npm test`, `npm run build`, `npm run test:ui`, and
`cargo test --manifest-path src-tauri/Cargo.toml`. CI has Windows, Linux, macOS and Android
jobs. Run the relevant install, play, and save checks on each supported device before release.

On desktop, Romora manages catalog app files and can relocate its storage directories.
On Android, the system installer manages catalog APKs, and SAF grants access to selected
library folders. Other apps control their own save access. Saves visible to Romora still
support the shared sync and conflict resolution workflow.

Record real-device checks separately in [TESTING.md](TESTING.md), including the device, app
version and date. Do not mark a device row complete from a desktop or browser preview.
