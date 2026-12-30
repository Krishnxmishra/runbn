# How runbn works

```
React interface (src/)
   │  Tauri commands and events
Rust backend (src-tauri/src/)
   ├─ hardware.rs   what this PC has
   ├─ catalog.rs    models from Hugging Face, filtered and cached
   ├─ compat.rs     will it run, how fast, and which version to pick
   ├─ models.rs     downloads and installed models
   ├─ engine.rs     starts llama.cpp and streams replies
   ├─ assistant.rs  what models are told about runbn, and their tools
   ├─ files.rs      text from added files, and which parts a model gets
   ├─ scan.rs       text in photos and scanned pages, recognised by Windows
   ├─ documents.rs  spotting requests for files, Excel and PDF output
   ├─ images.rs     image and video models, spotting requests, running the image engine
   ├─ mcp.rs        `runbn mcp`, the process coding apps start
   ├─ tasks.rs      jobs those apps hand to local models
   ├─ store.rs      conversations as JSON files
   └─ platform/     everything specific to one operating system
```

## Choices worth knowing

**Engine.** llama.cpp's server ships inside the installer, so there is nothing to set up. The Vulkan build covers NVIDIA, AMD and Intel graphics in one 57 MB folder and falls back to the processor. It listens on `127.0.0.1` with a random port and key, and Windows closes it if the app crashes.

**Pictures.** stable-diffusion.cpp ships next to llama.cpp. Each picture is one short-lived process, so its memory is free again afterwards, and the chat model is unloaded first. The two image models are listed by hand in `images.rs`, because each needs three matching files from different places.

A picture request reaches the image model in one of three ways: the wording is plainly a request in English (`images::request`), a chat model of 1.5B or more calls the `create_picture` tool, or the user picked the image model in the menu. If no image model is installed, runbn suggests one with an Install button.

**Videos.** The same engine makes them, with `--mode vid_gen` and a WebM file as the result, which the window can play by itself. `images::recipe` holds what each model needs: its files, steps, size and length, taken from the engine's own guides. Videos are stored with the pictures and told apart by their file type. LTX 2.5 isn't offered because its text and video decoder files need a Hugging Face account.

**Reading files.** Only the text of a file is kept, inside the conversation. PDFs are read by pdf.js in the window (`src/lib/pdf.ts`), everything else in `files.rs`. If all files of a chat fit into the room a model has, they go right in front of the message they were added to, so that even "solve" is understood. Otherwise the text is split into passages, and the ones that match the question best (BM25) go in front of it. Requests that need all of it, such as a summary, are answered from notes the model takes portion by portion (`Engine::take_notes`), up to 16 portions. A model gets up to 32K tokens of context for long files, or 64K with a graphics card, if memory allows. PDF pages without text are rendered and recognised by Windows (`scan.rs`).

**Making files.** Models write documents and slides as Markdown and tables as CSV, in a code block that opens in the side panel. `documents::reminder` recognises requests in English and a grammar then holds the model to that format, because small models forget it. Word files are built in `src/lib/word.ts`, PowerPoint files in `src/lib/powerpoint.ts`, Excel files in `documents.rs`, and PDFs by printing the preview in a hidden window. Formulas are only written to Excel if runbn could work them out itself, which keeps out ones that reach the internet.

**Connecting other apps.** Coding apps start `runbn.exe mcp`, which speaks MCP over stdin and stdout and passes each call to the open app on `127.0.0.1`, using a random port and key from `connect.json`. There is only one engine, so chats and jobs share it, and jobs wait while the user is chatting or a picture is being made. Jobs read `.csv`, `.tsv`, `.jsonl` and `.txt` files and always write a new file. Labels are enforced with a grammar. A job doesn't resume if runbn is closed, but finished rows are kept.

**Updates.** At launch and every 12 hours, runbn reads `latest.json` from the newest GitHub release. Nothing is installed until the user clicks. Updates must be signed with the key that matches `plugins.updater.pubkey`, so taking over the GitHub account isn't enough to push one.

**Which models are listed.** Anyone can upload to Hugging Face, so the front page reads from a short list of publishers and shows only models made by known organisations. It leaves out models that aren't for text chat, need a sign-in, or use an architecture the bundled engine can't load. The lists are at the top of `catalog.rs`. Search (`catalog::search`) has no such list. It covers all of Hugging Face and only leaves out what can't work: other architectures, models that don't chat, and ones that need a sign-in. Results name the uploader and say that runbn hasn't checked them.

**Compatibility.** Memory is estimated as model file + conversation cache + working buffers, compared with what the PC can spare after Windows takes its share. Speed is memory bandwidth divided by the bytes read per word, using typical bandwidth for processors, integrated graphics and graphics cards. These are approximations, and the interface says so.

**Which version is installed.** The best rating wins, then the best quality up to Q6. Versions below Q4 are offered only if nothing better runs.

**Downloads.** Files are resumed with range requests, retried when the connection drops, and checked against the SHA-256 that Hugging Face publishes. Unfinished downloads survive a restart.

**Long chats.** When a conversation outgrows the model's memory, the oldest exchanges are left out of what the model sees. They stay visible in the chat.

## Known limits

- Windows on x64 only.
- Models can draw pictures and animations as code (SVG and HTML), shown in a sandboxed panel. Photos and artwork need an image model.
- Image models make square pictures from text only: 1024 px with a graphics card, 768 px on integrated graphics, 512 px without either. They can't edit pictures. A follow-up such as "make it darker" makes a new picture from the combined description.
- Chat models can't look at pictures.
- Old Office formats (.doc, .ppt) can't be read. Text recognition only knows the languages installed in Windows, and struggles with formulas and handwriting.
- The smallest chat models only hand over picture requests written in English.
- Speed is estimated from typical hardware, not measured on the PC.
- Releases are unsigned, so Windows SmartScreen shows a warning.

## Adding macOS

1. Add `platform/macos.rs` with `detect_gpus`, `prepare_command`, `ChildGuard`, `ENGINE_BINARY` and `IMAGE_BINARY`.
2. Teach `scripts/fetch-runtime.mjs` to fetch the macOS builds of both engines.
3. Add `dmg` to the bundle targets and a macOS job to the release workflow.
