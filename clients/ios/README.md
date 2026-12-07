# Crabigator for iPhone, iPad, and Mac

A native SwiftUI app with a read-only UIKit terminal. Requires iOS 17 or later on iPhone and iPad, or macOS 15 or later via Mac Catalyst (Optimize for Mac). The Android app's final behavior is the reference; see [the commit-by-commit port log](docs/parity.md).

Each screen has its own **View** button. On the List and the PR board it ends the filter bar, after three chips: the activity window, projects, and the computer. The View panel repeats those three filters alongside the Ended sessions switch, then draws every other choice: how sessions are grouped, what a row shows, and its size and spacing. A sample row, drawn by the real row view, follows each change. On a session, View holds the terminal text, long lines, the terminal's height, the details drawer and the stats strip. A panel opens as a popover on an iPad and as a sheet on an iPhone.

**Group by** offers One list, Computer, Project, or Computer, then project on both the List and the PR board, and is saved on this device. The quick bar's project menu also toggles grouping by project, and its computer menu toggles grouping by computer, on both views. The PR board always keeps time bands; when project grouping is off, each row names its project in yellow. One list keeps computer names on session rows. Computer names use the same saved friendly names and colors across clients. Recaps share one blue color.

The List and the PR board each keep their own set of row items: recap, times, last prompt and completion, tools, compactions, context, git status and changes. The session's stats strip keeps a third set. Until a set is first changed, it follows the older Show recaps and Visible stats choices. Context starts on in a List row or the stats strip only if its older switch was on, or if every other stat there was on; on a PR board row it starts off. A fresh install hides Tools and Compactions, so context starts off everywhere. Turning it on or off saves the set, and the choice sticks.

The person button opens **Account**: notifications, voice transcripts, sign-in, pairing another device, MCP, and this device. The + button starts a session or watches a pull request. On an iPad with a session selected, a header button expands the board to full width or returns to the session.

## Build and run

Open `Crabigator.xcodeproj`, select Crabigator, and choose an iPhone or iPad. The project uses the NewsBlur team (`HR7P97SD72`), application ID `com.newsblur.crabigator`, and shared app group `group.com.newsblur.crabigator`.

```sh
xcodebuild -project clients/ios/Crabigator.xcodeproj -scheme Crabigator \
  -destination 'platform=iOS Simulator,name=iPhone 17e' \
  -derivedDataPath clients/ios/build build
```

If several runtimes have an iPhone 17e, use its simulator ID instead of its name. Install with `xcrun simctl install DEVICE clients/ios/build/Build/Products/Debug-iphonesimulator/Crabigator.app`. Launch with `xcrun simctl launch DEVICE com.newsblur.crabigator`.

To build the Mac Catalyst app (first add the Rust targets with `~/.cargo/bin/rustup target add aarch64-apple-ios-macabi x86_64-apple-ios-macabi` — `x86_64` is needed for universal Release archives — and sign into the NewsBlur developer account in Xcode → Settings → Accounts so automatic signing can create Mac Catalyst profiles):

```sh
xcodebuild -project clients/ios/Crabigator.xcodeproj -scheme Crabigator \
  -destination 'platform=macOS,variant=Mac Catalyst' \
  -derivedDataPath clients/ios/build -allowProvisioningUpdates build
```

All three targets keep their shared bundle IDs (`com.newsblur.crabigator`, `.NotificationService`, `.NotificationContentExtension`) and reuse the existing APNs topic. Mac builds use sandboxed `*.mac.entitlements` files (`com.apple.developer.aps-environment`, outbound network, microphone input, `group.com.newsblur.crabigator`, and the Data Protection Keychain).

Run `crabigator pair` on a paired computer, then enter its code in the app. The Server control supports a compatible HTTPS deployment. Pairing credentials live in a device-only shared Keychain entry; neither credentials nor prompts are included in notification transport payloads.

**Try a demo** on the pairing screen opens an offline walkthrough with sample
sessions, a PR board, a question, and local sample messages. It neither changes
pairing credentials nor sends demo messages to a server. Privacy information is
linked from pairing and Account at <https://drinkcrabigator.com/privacy>.

All three shipping targets include a privacy manifest declaring app preferences,
shared app-group preferences, and elapsed-time measurement. Archive the
`Crabigator` scheme for a generic iOS device, then export with the
`app-store-connect` method and automatic signing. The export must use App Store
profiles for the app and both notification extensions.

The checked-in project is ready to open without extra packages. To regenerate it after adding source files, install the Ruby `xcodeproj` gem and run `ruby clients/ios/scripts/generate-project.rb`. The icons, logo and wordmark come from the pixel grids in `scripts/render-brand.swift`. Edit a grid there, then run `swift scripts/render-brand.swift` to redraw both apps' images, the dashboard's SVGs and `assets/brand/`.

## Apple notifications

The app uses APNs directly. Firebase continues to serve Android. Enable Push Notifications for the application ID, register the NotificationService and NotificationContentExtension IDs, and enable the shared app group and Keychain group for all three targets. Xcode automatic signing needs the NewsBlur developer account signed in. A development certificate alone cannot create the required profiles.

The Worker requires migration `0023_apple_push.sql` and an `APNS_CREDENTIALS` secret with these fields:

```json
{"team_id":"HR7P97SD72","key_id":"YOUR_APNS_KEY_ID","topic":"com.newsblur.crabigator","private_key":"YOUR_P8_KEY_CONTENTS"}
```

Store the secret through Wrangler's secret input; never put it in this repository. Deploy using the repository's official deployment instructions after reviewing the prepared changes. Migration 0023 preserves existing Android registrations. Tests cover independence between Apple and Firebase provider failures.

The device registers its token, signing environment, and sound preference after pairing. Enable notifications in Account → Notifications. Question sound starts on. Permission sound starts off on iPhone and iPad, and on on Mac. A saved sound preference carries over to both switches. The notification service extension loads the current prompt using the shared Keychain credential. Choices and free-text replies carry the displayed prompt revision; changed or disconnected prompts cannot receive stale answers. Ambiguous input failures are never retried by the app.

A question notification shows the question, then every choice on one line. Long-pressing it opens the content extension, which lists every question with its choices and their descriptions. Each choice is a button there; multi-select questions get checkboxes and a Submit button. Answers from that view use the same revision check as the app, and a locked device opens the session instead of answering. The expanded card hides the system action buttons, so each choice appears once. If the custom view cannot load, the system actions remain available as a fallback. A notification without choice buttons, such as a multi-select question, gets an Open session button, because iOS only expands a notification that has a regular button.

The service extension registers each prompt's buttons as a notification category. The content extension can only match categories listed in its `Info.plist`, so prompts reuse 24 numbered slots; a slot is never shared by two sessions' visible notifications. Each button names the session and revision it was made for, so a reused slot cannot answer another prompt. If every slot is busy, the notification falls back to generic “Choose 1” buttons. When the content extension cannot read the shared credential, its buttons hand the answer to the app and its choices open the session.

Answering in the CLI sends a silent dismissal with the resolved prompt revision. The app removes that revision and older notifications immediately when the push arrives, preserving newer questions. Every background wake also checks all visible session notifications in parallel, since iOS may coalesce pushes while the app is suspended. Each new alert lets the service extension clean up resolved notifications from other sessions too.

Apple background delivery is best effort, so dismissal on a locked or suspended phone can still be delayed. A resolved prompt already in transit can produce a passive “resolved” notification; foreground/background reconciliation removes it. The service extension cannot retract an alert before delivery. See Apple's [background notification documentation](https://developer.apple.com/documentation/usernotifications/pushing-background-updates-to-your-app) and [service extension documentation](https://developer.apple.com/documentation/usernotifications/modifying-content-in-newly-delivered-notifications).

## Verification

See [the current verification report](docs/verification.md) for results and pending physical-device checks.

```sh
xcodebuild -project clients/ios/Crabigator.xcodeproj -scheme Crabigator \
  -destination 'platform=iOS Simulator,id=DEVICE' \
  -derivedDataPath clients/ios/build -only-testing:CrabigatorTests test
```

The filter bar, the View panels, Account and the + menu have their own UI tests on a sample roster, with no pairing. They run on an iPhone or an iPad simulator and keep a screenshot of each screen in the result bundle:

```sh
xcodebuild -project clients/ios/Crabigator.xcodeproj -scheme Crabigator \
  -destination 'platform=iOS Simulator,id=DEVICE' \
  -derivedDataPath clients/ios/build -only-testing:CrabigatorUITests/ViewPanelTests \
  -resultBundlePath /tmp/crabigator-view-panels.xcresult test
```

The live UI check is opt-in and requires an already paired simulator with a session containing scrollback. It opens List, PR board, a live terminal and the session's View panel, verifies read-only terminal taps and follow-output, and returns to the board. On tablets it checks that changing modes preserves the sidebar. It does not send input to a session.

```sh
TEST_RUNNER_CRABIGATOR_TEST_SESSION_ID=SESSION_ID TEST_RUNNER_CRABIGATOR_LIVE_UI_TESTS=1 xcodebuild \
  -project clients/ios/Crabigator.xcodeproj -scheme Crabigator \
  -destination 'platform=iOS Simulator,id=DEVICE' \
  -derivedDataPath clients/ios/build -only-testing:CrabigatorUITests/ReadingTests \
  -resultBundlePath /tmp/crabigator-reading.xcresult test
```

For repeatable native scroll measurements, use `scripts/profile-scroll.sh DEVICE SESSION_ID`. Each XCTest measurement includes its complete gesture sequence; screenshots and measurements are retained in the result bundle. Simulator timing is useful for regressions but does not prove physical-device frame rates.

`docs/user-prompts.local.md` is a private research export excluded from Git. Regenerate it with `python3 clients/ios/scripts/collect-history.py`. It collects this repository's user messages from October 7 onward, excluding subagent copies, system instructions, assistant responses, and tool output. `docs/android-commits.md` records the corresponding Git history.
