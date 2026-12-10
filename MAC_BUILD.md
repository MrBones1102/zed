# Building the lab release on a Mac

This turns a published Windows lab release into a Mac download as well. You need a Mac,
about two hours the first time (mostly waiting), and roughly 100 GB of free disk space.
You don't need to know anything about the code.

## 1. Check your Mac

Apple menu > **About This Mac**:

- **Chip: Apple M1/M2/M3/M4…** means Apple Silicon. The build is for Apple Silicon Macs.
- **Processor: Intel…** means an Intel Mac. The build is for Intel Macs. Tell the fork
  maintainer, since the lab may need both kinds.
- **macOS** must be version 26 or newer to install Xcode 26.

## 2. One-time setup

1. Install **Xcode 26 or newer** from the App Store (the full app, about 15 GB). Open it
   once and let it install its components.
2. In Terminal:
   ```bash
   sudo xcode-select --switch /Applications/Xcode.app/Contents/Developer
   sudo xcodebuild -license accept
   xcodebuild -downloadComponent MetalToolchain
   ```
3. Install Rust:
   ```bash
   curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
   ```
   Then close and reopen Terminal.
4. Install Node.js (the LTS installer from https://nodejs.org, or `brew install node`).
   The build uses it to add the license agreement to the DMG.
5. Get the code (a few GB):
   ```bash
   git clone --filter=blob:none --branch lab/main https://github.com/MrBones1102/zed.git ~/zed-lab
   ```

## 3. Build a release

Replace `lab-v1.32.0-1` with the release you were asked to build (see
https://github.com/MrBones1102/zed/releases).

```bash
cd ~/zed-lab
git checkout lab/main
git pull
script/lab-release-mac.sh lab-v1.32.0-1
```

The script refuses to build if the code has changed since that release, so the Mac
version always matches the Windows one.

The first build takes an hour or more; your Mac will be busy and its fans may run. Later
builds are faster. When it finishes, it prints the path of the DMG, for example
`target/lab-release/zed-lab-v1.32.0-1-macos-aarch64.dmg`.

## 4. Test it

1. Open the DMG and drag **Zed Preview** to Applications.
2. Open it. macOS will block it because it isn't notarized by Apple. Either:
   - System Settings > **Privacy & Security**, scroll down, click **Open Anyway**, or
   - in Terminal: `xattr -dr com.apple.quarantine "/Applications/Zed Preview.app"`
3. Check:
   - Zed menu > About Zed says Zed Preview and the expected version.
   - A Python file with an f-string like `f"{name!r:>10}"`: the `!r` and `:>10` have
     their own color.
   - Open an SVG, run "svg: open preview" from the command palette (Cmd+Shift+P), and
     zoom with Cmd+scroll.

## 5. Hand it over

Send the DMG to the fork maintainer (it's too big for most email; use a shared drive).

If you've been given write access to the fork and have the GitHub CLI (`brew install gh`,
then `gh auth login`), you can attach it to the release yourself instead:

```bash
gh release upload lab-v1.32.0-1 target/lab-release/zed-lab-v1.32.0-1-macos-aarch64.dmg --repo MrBones1102/zed
```

(Use the DMG name the build printed. Passing `--upload` to the build script does the same
thing at the end of a build.)

## Freeing the disk space afterwards

The build leaves about 50–100 GB in `~/zed-lab/target`. If you won't build again soon:

```bash
rm -rf ~/zed-lab/target
```
