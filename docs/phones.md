# Undertone on phones

The phone apps are the same program as the one for Windows: the same Rust core,
the same interface, laid out for a narrow screen. What a computer has and a phone
does not (windows, the mini player, the notification area, choosing folders) is
left out.

## Install it on Android

Android 8 or newer.

1. On the phone, open the
   [latest release](https://github.com/alfurmerer/undertone/releases/latest) and
   download `Undertone-Android.apk`.
2. Open the file. Android asks once whether the app you downloaded it with may
   install others. Play Protect may ask to scan it first.
3. In Undertone, tap **Look for music on this phone**. It reads the `Music` and
   `Download` folders. Downloads go to `Music/Undertone`.

Updates install over the old version and keep everything.

## Install it on an iPhone

iOS 16.4 or newer, and a computer once.

Apple only runs apps that are signed. The file in the release is not, because a
signature for everyone needs a paid Apple developer account. Instead you sign it
for your own phone, with your own Apple ID:

1. Install [AltStore](https://altstore.io) (or [Sideloadly](https://sideloadly.io))
   on your computer and connect the phone with a cable.
2. Download `Undertone-iPhone.ipa` from the
   [latest release](https://github.com/alfurmerer/undertone/releases/latest) and
   open it with that program. It asks for your Apple ID; Undertone never sees it.
3. On the phone, allow the app under **Settings › General › VPN & Device
   Management**, and turn on **Settings › Privacy & Security › Developer Mode**.

With a free Apple ID the signature lasts seven days and covers three apps.
AltStore renews it by itself while the computer is on the same Wi-Fi. With a paid
developer account it lasts a year.

To add songs, copy them into **Files › On My iPhone › Undertone**, or drag them
there from Finder or iTunes, then tap **Look for music on this phone**.

## Build the Android app

You need the Android SDK with an NDK, Java 21, and the Rust targets
`aarch64-linux-android` and `armv7-linux-androideabi`. Set `JAVA_HOME`,
`ANDROID_HOME`, `NDK_HOME` and `ANDROID_NDK_HOME`, then:

```
npm install
npm run tauri android build -- --apk --target aarch64 armv7
```

On Windows, also set `CMAKE_GENERATOR` to `Unix Makefiles`, put the NDK's
`prebuilt/windows-x86_64/bin` on the `PATH` for its `make`, turn on Developer
Mode (the build makes a symbolic link), and keep the project in a short folder:
Android's tools stumble over long paths.

To sign it, point the variable `UNDERTONE_SIGNING` at a file outside this
repository with `storeFile`, `storePassword`, `keyAlias` and `keyPassword`.
Without it the package is unsigned. Android only accepts updates signed with the
same key, so keep that key safe.

## Build the iPhone app

This needs a Mac. The workflow **iPhone app** borrows one from GitHub: start it
under **Actions**, and it leaves an unsigned `.ipa`. On your own Mac with Xcode:

```
npm install
npm run tauri ios init
npm run tauri ios build -- --no-sign
```

## How it works

| Part | Android | iPhone |
| --- | --- | --- |
| Sound | AAudio | Core Audio |
| Plays on with the screen off | `MediaService.kt`, a foreground service | Background audio |
| Lock screen and headphone buttons | Media session in the same service | Now Playing centre |
| Encryption | rustls, with Mozilla's list of authorities | The system's |
| Keys for sources | A file in the app's private folder | The same |

`src-tauri/src/system/phone.rs` holds the Rust half. The Android half is in
`src-tauri/gen/android/app/src/main/java/app/undertone/player`, and `src/layouts/Phone.tsx`
is the phone layout. Narrow the window of a development build in the browser tools
to see it on a computer.
