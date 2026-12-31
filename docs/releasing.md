# Making a release

1. Raise the version in `package.json`, `src-tauri/tauri.conf.json` and
   `src-tauri/Cargo.toml`, and run the tests in [architecture.md](architecture.md#testing).
2. Build the Windows installer and the Android package
   ([phones.md](phones.md#build-the-android-app)). Use a `CARGO_HOME` and a
   project folder that do not contain your name: Rust writes both paths into the
   programs it makes.
3. Push a tag such as `v0.2.0`. The workflow **iPhone app** builds the `.ipa` and
   adds it to a draft release.
4. Add the two other files to the draft as `Undertone-Windows.exe` and
   `Undertone-Android.apk`, then publish it. The website links to these names, so
   it always offers the newest version.
