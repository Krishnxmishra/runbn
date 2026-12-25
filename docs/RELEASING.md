# Releasing

## First-time setup

1. Create a **public** GitHub repository and push this project to `main`.
2. In **Settings → Pages**, set **Source** to **GitHub Actions**.
3. Run the **Website** workflow once from the **Actions** tab.

The website works out the repository name by itself, so its links need no editing. The site appears at `https://<owner>.github.io/<repository>`.

## The signing key

Installed copies only accept updates signed with the private key that matches `plugins.updater.pubkey` in `src-tauri/tauri.conf.json`. **Back it up somewhere safe and never commit it.** If it's lost, nobody who has runbn installed can receive another update.

## Publish a version

1. Set the new version in `src-tauri/tauri.conf.json`, `src-tauri/Cargo.toml` and `package.json`. Set `NEWS` in `src/components/UpdateNotice.tsx`, which people see once after updating. If a major feature was added or removed, note it under **Version history** in `website/docs.template.html`.
2. Build the signed installer:

   ```sh
   export TAURI_SIGNING_PRIVATE_KEY_PATH=~/.tauri/runbn.key TAURI_SIGNING_PRIVATE_KEY_PASSWORD=
   npm run release
   ```

3. Commit, push, and create a release named after the version, such as `v0.1.1`, with the three files from `src-tauri/target/publish`. Always include `latest.json`, because installed copies look for it in the newest release.

To let GitHub build releases instead, save the key's contents as the repository secret `TAURI_SIGNING_PRIVATE_KEY`, then run the **Release** workflow for a tag. It creates a draft for you to try and publish.

## Build the installer on your own PC

```sh
npm install
npm run package
```

## Upgrade the AI engines

runbn ships one pinned build each of llama.cpp (chat) and stable-diffusion.cpp (pictures). For the second, change `IMAGE_BUILD`, `IMAGE_ZIP` and `IMAGE_SHA256` in the same script, then make a picture to check it. The steps below are for llama.cpp. New model families often need a newer one.

1. In `scripts/fetch-runtime.mjs`, change `BUILD` and `SHA256`. The checksum is listed next to `llama-<build>-bin-win-vulkan-x64.zip` on the [llama.cpp releases page](https://github.com/ggml-org/llama.cpp/releases). Prefer the build behind a stable release over a nightly.
2. Run `npm run runtime -- --architectures`. This downloads the engine and updates the list of model types it supports.
3. Install a model, chat with it, and commit the changes.

## Preview the website

```sh
npm run website
npx vite preview --outDir website/dist
```

Set `RUNBN_REPO=owner/name` to preview with real links before a git remote exists.
