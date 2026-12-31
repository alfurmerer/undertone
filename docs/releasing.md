# Making a release

1. Raise the version in `package.json`, `src-tauri/tauri.conf.json` and
   `src-tauri/Cargo.toml`, and run the tests in [architecture.md](architecture.md#testing).
2. Build the Windows installer and the Android package
   ([phones.md](phones.md#build-the-android-app)). Use a `CARGO_HOME` and a
   project folder that do not contain your name: Rust writes both paths into the
   programs it makes.
3. Draft a release with a new tag such as `v0.2.0`. Add the two files as
   `Undertone-Windows.exe` and `Undertone-Android.apk`.
4. Under **Actions › iPhone app**, run the workflow with that tag as the release.
   It builds the `.ipa` and adds it to the draft.
5. Publish the draft. The website links to these file names, so it always offers
   the newest version.
