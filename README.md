<p align="center"><img src="website/icon.svg" width="112" alt="runbn"></p>

# runbn

**Run your AI locally.** Discover, download and chat with open-weight AI models, right on your computer. No terminal, no configuration, no account.

1. Download `runbn-setup.exe` from the [latest release](../../releases/latest) and open it.
2. runbn checks your hardware and suggests a model that suits it.
3. Click **Install**, then start chatting.

Works on 64-bit Windows 10 and 11. See the [documentation](https://krishnxmishra.github.io/runbn/docs.html) for help.

**Files.** Add PDF, Word, Excel, PowerPoint and text files, photos and scans to a chat and ask about them. Ask for a letter, spreadsheet or presentation, or say "give me that as a PDF", and the file lands in your Downloads folder. All of it happens on your PC.

**Pictures too.** Install an image model such as Z-Image Turbo or FLUX.2 Klein, then ask for a picture in any chat. runbn switches to the image model by itself. This needs about 16 GB of memory, and a picture takes a minute or two on integrated graphics.

**Short videos.** Install FastWan 2.2, Wan 2.1 or LTX 2.3 and ask for a video. Clips are silent, 2 to 5 seconds long and take minutes to make. You'll want a graphics card with 8 GB or more.

**Any model you like.** runbn suggests models that suit your PC, and the search box finds the rest: every chat model on Hugging Face that its engine can run and that doesn't need an account.

> **Windows may show “Windows protected your PC”.** runbn is new and open source, so Windows doesn't recognize it yet. Choose *More info*, then *Run anyway*. Each release includes a SHA-256 checksum.

## Use your local models from coding apps

Turn on **Workers** in the sidebar, then paste the setup message into Claude Code, Cursor, VS Code or any other app that supports MCP. After that you can ask it things like:

> Use runbn to label every row in reviews.csv as bug, praise or question. Try 20 rows first.

A local model works through the file in the background and writes the results to a new file. You can also ask for a runbn chat about a text file: runbn reads the file itself, and the chat appears in its sidebar so you can carry on there. Nothing needs hosting. The connection is off by default, only reachable from your own PC, and protected by a key. In file jobs, rows aren't sent to the coding app, but if that app opens the file or the results itself, its AI provider may see them. In chats, connected apps can have any text file on the PC read and they get the answers, so only connect apps you trust.

## Privacy

Chats, pictures, settings and models are stored in `%LOCALAPPDATA%\app.runbn.desktop`. There is no telemetry and there are no accounts. runbn uses the internet for three things:

| When | What it contacts |
| --- | --- |
| Loading the list of models (cached for 12 hours), and searching for more | `huggingface.co` |
| Downloading a model you chose | `huggingface.co` and its download servers |
| Checking for a new version of runbn, and downloading it if you click Update | `github.com` and its download servers |

Hugging Face can see your IP address, what you search for and which files you download. Installed models work offline. Two parts of Windows can also go online: the installer fetches Microsoft's WebView2 if your PC doesn't have it, and links you click open in your browser.

## Build it yourself

You need Windows, [Node.js 22](https://nodejs.org), [Rust](https://rustup.rs), and the *Desktop development with C++* workload from the [Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/).

```sh
npm install
npm run app       # run it in development
npm test          # backend tests
npm run package   # build the installer
```

The installer appears in `src-tauri/target/release/bundle/nsis/`. See [docs/RELEASING.md](docs/RELEASING.md) for releases and the website, and [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) for how it works.

## Credits

runbn is a friendly face on [llama.cpp](https://github.com/ggml-org/llama.cpp) and [stable-diffusion.cpp](https://github.com/leejet/stable-diffusion.cpp) (both MIT), built with [Tauri](https://tauri.app). [pdf.js](https://github.com/mozilla/pdf.js) (Apache 2.0) reads PDFs. Models come from [Hugging Face](https://huggingface.co) and have their own licenses, linked from each model's details.

Made by Krishna Mishra, founder of Newel. [MIT License](LICENSE)
