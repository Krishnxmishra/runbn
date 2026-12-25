# Releasing

## First-time setup

1. Create a **public** GitHub repository and push this project to `main`.
2. In **Settings → Pages**, set **Source** to **GitHub Actions**.
3. Run the **Website** workflow once from the **Actions** tab.

The website works out the repository name by itself, so its links need no editing. The site appears at `https://<owner>.github.io/<repository>`.

## Publish a version

1. Set the new version in `src-tauri/tauri.conf.json`, `src-tauri/Cargo.toml` and `package.json`.
2. Commit, then push a matching tag:

   ```sh
   git tag v0.1.0
   git push origin main v0.1.0
   ```

3. The **Release** workflow builds the installer and creates a **draft** release.
4. Download the installer from the draft and try it on a real PC.
5. Publish the draft. The website's download button always points to the latest published release, so it works from this moment on.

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
