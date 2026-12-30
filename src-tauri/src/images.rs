//! Making pictures and videos: which models runbn offers for it, spotting when someone wants
//! one, and running the image engine, which does both. Each picture or video is one short-lived background process, so the
//! memory it needs is given back as soon as it is done.

use crate::catalog::{Model, ModelFile, Variant};
use crate::compat;
use crate::hardware::Hardware;
use crate::models::{Installed, Library};
use crate::platform::{self, ChildGuard};
use crate::store::{Message, Picture};
use regex::Regex;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::LazyLock;
use tokio::io::AsyncReadExt;
use tokio::process::Command;

pub const CATEGORY: &str = "images";
pub const VIDEO: &str = "video";

type Source = (&'static str, &'static str, u64, &'static str);

/// Both image models read prompts with this text model.
const READER: Source = (
    "unsloth/Qwen3-4B-GGUF",
    "Qwen3-4B-Q4_K_M.gguf",
    2_497_281_312,
    "f6f851777709861056efcdad3af01da38b31223a3ba26e61a4f8bf3a2195813a",
);
/// Both Wan video models read prompts with this one.
const WAN_READER: Source = (
    "city96/umt5-xxl-encoder-gguf",
    "umt5-xxl-encoder-Q4_K_M.gguf",
    3_655_145_312,
    "17cf97a5bbbc60a646d6105b832b6f657ce904a8a1ad970e4b59df0c67584a40",
);

/// How the engine has to run one model.
struct Recipe {
    /// What each file is, in the order they are listed for the model.
    parts: &'static [&'static str],
    steps: u32,
    settings: &'static [&'static str],
    /// Only for video models.
    clip: Option<Clip>,
}

pub struct Clip {
    width: u32,
    height: u32,
    frames: u32,
    fps: u32,
    /// Graphics memory, in GB, from which this model runs comfortably.
    pub graphics: f64,
}

const PICTURE_PARTS: &[&str] = &["--diffusion-model", "--llm", "--vae"];
const WAN_PARTS: &[&str] = &["--diffusion-model", "--t5xxl", "--vae"];
const FLAWS: &str = "worst quality, low quality, blurry, distorted, static, subtitles, watermark";

/// Settings come from the engine's own guides, `docs/models` in stable-diffusion.cpp.
fn recipe(id: &str) -> Recipe {
    match id {
        "FastVideo/FastWan2.2-TI2V-5B-FullAttn-Diffusers" => Recipe {
            parts: WAN_PARTS,
            steps: 3,
            settings: &[
                "--cfg-scale",
                "1.0",
                "--sampling-method",
                "lcm",
                "--sigmas",
                "1,0.757,0.522,0",
            ],
            clip: Some(Clip {
                width: 832,
                height: 480,
                frames: 81,
                fps: 16,
                graphics: 7.5,
            }),
        },
        "Wan-AI/Wan2.1-T2V-1.3B" => Recipe {
            parts: WAN_PARTS,
            steps: 20,
            settings: &[
                "--cfg-scale",
                "6.0",
                "--sampling-method",
                "euler",
                "--flow-shift",
                "3.0",
                "--negative-prompt",
                FLAWS,
            ],
            clip: Some(Clip {
                width: 832,
                height: 480,
                frames: 33,
                fps: 16,
                graphics: 5.5,
            }),
        },
        "Lightricks/LTX-2.3" => Recipe {
            parts: &[
                "--diffusion-model",
                "--llm",
                "--embeddings-connectors",
                "--vae",
            ],
            steps: 8,
            settings: &["--cfg-scale", "1.0", "--sampling-method", "euler"],
            clip: Some(Clip {
                width: 768,
                height: 512,
                frames: 121,
                fps: 24,
                graphics: 23.0,
            }),
        },
        _ => Recipe {
            parts: PICTURE_PARTS,
            steps: if id.contains("klein") { 4 } else { 8 },
            settings: &["--cfg-scale", "1.0"],
            clip: None,
        },
    }
}

/// The size and length of what a video model makes. Nothing for other models.
pub fn clip(id: &str) -> Option<Clip> {
    recipe(id).clip
}

/// Image and video models come as matching files from different places, so unlike chat models
/// they are listed by hand. Files are in the order of `Recipe::parts`.
pub fn models() -> Vec<Model> {
    let model = |id: &str,
                 name: &str,
                 creator: &str,
                 category: &str,
                 about: &str,
                 created: &str,
                 params,
                 sources: &[Source]| {
        let files: Vec<ModelFile> = sources
            .iter()
            .map(|(repo, path, size, sha256)| ModelFile {
                repo: Some(repo.to_string()),
                path: path.to_string(),
                size: *size,
                sha256: Some(sha256.to_string()),
            })
            .collect();
        Model {
            id: id.into(),
            name: name.into(),
            creator: creator.into(),
            description: about.into(),
            categories: vec![category.into()],
            params,
            active_ratio: 1.0,
            created: created.into(),
            variants: vec![Variant {
                quant: "Q4".into(),
                quality: 40,
                size: files.iter().map(|f| f.size).sum(),
                files,
            }],
            ..Default::default()
        }
    };
    vec![
        model(
            "leejet/Z-Image-Turbo-GGUF",
            "Z-Image Turbo",
            "Alibaba",
            CATEGORY,
            "Makes realistic photos and art from a description, and can write words in pictures.",
            "2025-11-27",
            6_000_000_000,
            &[
                (
                    "leejet/Z-Image-Turbo-GGUF",
                    "z_image_turbo-Q4_K.gguf",
                    3_864_250_304,
                    "14b375ab4f226bc5378f68f37e899ef3c2242b8541e61e2bc1aff40976086fbd",
                ),
                READER,
                (
                    "Comfy-Org/z_image_turbo",
                    "split_files/vae/ae.safetensors",
                    335_304_388,
                    "afc8e28272cd15db3919bacdb6918ce9c1ed22e96cb12c4d5ed0fba823529e38",
                ),
            ],
        ),
        model(
            "leejet/FLUX.2-klein-4B-GGUF",
            "FLUX.2 Klein 4B",
            "Black Forest Labs",
            CATEGORY,
            "Makes photos and art from a description. A smaller download that needs fewer steps.",
            "2026-01-15",
            4_000_000_000,
            &[
                (
                    "leejet/FLUX.2-klein-4B-GGUF",
                    "flux-2-klein-4b-Q4_0.gguf",
                    2_460_378_560,
                    "d1023499ef3f2f82ff7c50e6778495195c1b6cc34835741778868428111f9ff4",
                ),
                READER,
                (
                    "Comfy-Org/flux2-klein-4B",
                    "split_files/vae/flux2-vae.safetensors",
                    336_211_292,
                    "868fe7b343cc8f3a19dbcfcafbc3d5f888802be3f89bd81b65b3621a066ce8f3",
                ),
            ],
        ),
        model(
            "FastVideo/FastWan2.2-TI2V-5B-FullAttn-Diffusers",
            "FastWan 2.2 5B",
            "FastVideo and Alibaba",
            VIDEO,
            "Makes 5-second silent clips from a description. The quickest video model here.",
            "2025-08-02",
            5_000_000_000,
            &[
                (
                    "Green-Sky/FastWan2.2-TI2V-5B-FullAttn-GGUF",
                    "FastWan2.2-TI2V-5B-q6_k.gguf",
                    4_210_247_200,
                    "416a87e30f2328dbefd7666ac90b395ead74f443748ff31c83483ac4ac6121cc",
                ),
                WAN_READER,
                (
                    "Comfy-Org/Wan-2.2",
                    "split_files/vae/wan2.2_vae.safetensors",
                    1_409_400_960,
                    "e40321bd36b9709991dae2530eb4ac303dd168276980d3e9bc4b6e2b75fed156",
                ),
            ],
        ),
        model(
            "Wan-AI/Wan2.1-T2V-1.3B",
            "Wan 2.1 1.3B",
            "Alibaba",
            VIDEO,
            "Makes 2-second silent clips from a description. The smallest video model here.",
            "2025-02-25",
            1_300_000_000,
            &[
                (
                    "Comfy-Org/Wan-2.1",
                    "split_files/diffusion_models/wan2.1_t2v_1.3B_fp16.safetensors",
                    2_838_303_560,
                    "be531024cd9018cb5b48c40cfbb6a6191645b1c792eb8bf4f8c1c6e10f924dc5",
                ),
                WAN_READER,
                (
                    "Comfy-Org/Wan-2.1",
                    "split_files/vae/wan_2.1_vae.safetensors",
                    253_815_318,
                    "2fc39d31359a4b0a64f55876d8ff7fa8d780956ae2cb13463b0223e15148976b",
                ),
            ],
        ),
        model(
            "Lightricks/LTX-2.3",
            "LTX 2.3 22B",
            "Lightricks",
            VIDEO,
            "Makes 5-second silent clips from a description. Large, for powerful graphics cards.",
            "2026-03-05",
            22_000_000_000,
            &[
                (
                    "unsloth/LTX-2.3-GGUF",
                    "distilled-1.1/ltx-2.3-22b-distilled-1.1-Q4_K_M.gguf",
                    14_194_441_248,
                    "5d09efdc0b8ec2054c44a05366cd7c6634ffa333b379b1f8baf018a78974b73d",
                ),
                (
                    "unsloth/gemma-3-12b-it-qat-GGUF",
                    "gemma-3-12b-it-qat-UD-Q4_K_XL.gguf",
                    7_432_229_248,
                    "da98f81c86916ed1c76b3eeda56b25cb7b8352b01093e2edb8028110fe2cb53b",
                ),
                (
                    "unsloth/LTX-2.3-GGUF",
                    "text_encoders/ltx-2.3-22b-distilled_embeddings_connectors.safetensors",
                    2_312_144_712,
                    "c61cbb396e2a8175d8b2da51f0fdac885a4ccd22c9f64dafa5aa2c455dc8a507",
                ),
                (
                    "unsloth/LTX-2.3-GGUF",
                    "vae/ltx-2.3-22b-distilled_video_vae.safetensors",
                    1_452_256_522,
                    "e68d6d8f8a42942ac9b862cc315beb3bc30805a8876c7ad63ba5bf7a2b8e168a",
                ),
            ],
        ),
    ]
}

// ---------- Spotting requests ----------

static NOT_A_PICTURE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(svg|html|css|code|animat\w*|game|web ?(site|page)|charts?|graphs?|diagrams?|flowcharts?|prompts?|explain|describe|how|what|which|why|model|models|conclusions?|documents?|docx?|word file|pdf|excel|xlsx|spreadsheets?|letter|contract|report|essay|cv|resume|invoice|presentations?|slides?|powerpoint|pptx)\b").unwrap()
});
static PICTURE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?is)\b(?:generate|create|make|draw|paint|design|render|produce|show me|give me|want|need|imagine)\b.{0,40}?\b((?:image|picture|photo(?:graph)?|pic|portrait|wallpaper|painting|illustration|artwork|poster|drawing)s?)\b(.*)").unwrap()
});
static MOVING: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?is)\b(?:generate|create|make|film|animate|render|produce|show me|give me|want|need|imagine)\b.{0,40}?\b((?:video|movie|clip|footage|film)s?)\b(.*)").unwrap()
});
/// Messages about videos that already exist, or about words that go with one.
static ABOUT_VIDEO: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(scripts?|ideas?|titles?|captions?|thumbnails?|summary|summari[sz]e|transcripts?|youtube|tiktok|players?|edit\w*|storyboards?|lists?|calls?|editors?|reviews?|quiz|email|post)\b|https?:").unwrap()
});
static DRAW: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?is)^\W*(?:(?:hey|hi|ok|okay|please|pls|now|can you|could you|will you|would you)[\s,]+)*(?:draw|paint|sketch)\s+(?:me\s+)?(.+)").unwrap()
});
pub static CHANGE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^\W*(?:(?:please|ok|okay|now|and|but|nice|great|cool)[\s,]+)*(make it|make the|make them|add|remove|change|with|without|same|another|again|more|less|try|instead|put|turn)\b").unwrap()
});
static AGAIN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^\W*(?:please\s+)?(another( one)?|again|try again|one more|same again)\W*$")
        .unwrap()
});

#[derive(Debug, PartialEq)]
pub enum Request {
    /// Clearly wants a photo or picture.
    Picture(String),
    /// Clearly wants a video.
    Video(String),
    /// "Draw a cat": best painted, but a chat model can sketch it in code.
    Drawing(String),
}

impl Request {
    pub fn prompt(&self) -> &str {
        match self {
            Self::Picture(p) | Self::Video(p) | Self::Drawing(p) => p,
        }
    }
}

/// Recognises plain requests for a picture or video without involving a model, so even the smallest
/// chat models hand them over reliably. Returns what to paint.
pub fn request(messages: &[Message]) -> Option<Request> {
    let (last, earlier) = messages.split_last()?;
    if !last.files.is_empty() {
        return None;
    }
    let text = last.content.trim();
    if let Some(previous) = earlier.last().and_then(|m| m.picture.as_ref()) {
        let more = if previous.moves() {
            Request::Video
        } else {
            Request::Picture
        };
        if AGAIN.is_match(text) {
            return Some(more(previous.prompt.clone()));
        }
        // "Make a video of it" is a new wish, not a change to the picture.
        if text.len() < 160
            && CHANGE.is_match(text)
            && !NOT_A_PICTURE.is_match(text)
            && (previous.moves() || !MOVING.is_match(text))
        {
            return Some(more(format!("{}. {text}", previous.prompt)));
        }
    }
    // "Try again" once the suggested image model is installed.
    if earlier.len() >= 2 && AGAIN.is_match(text) {
        return request(&earlier[..earlier.len() - 1]);
    }
    // Long messages are usually about something else, and mention pictures in passing.
    if text.len() > 600 || NOT_A_PICTURE.is_match(text) {
        return None;
    }
    let picture = PICTURE.captures(text);
    let video = MOVING
        .captures(text)
        .filter(|_| !ABOUT_VIDEO.is_match(text));
    let at = |found: &Option<regex::Captures>| {
        found.as_ref().map_or(usize::MAX, |f| {
            f.get(1).map_or(usize::MAX, |noun| noun.start())
        })
    };
    // "A photo of a man filming a video" is a photo: what is named first is what is wanted.
    let moving = at(&video) < at(&picture);
    if let Some(found) = if moving { video } else { picture } {
        let rest = found[2].trim();
        let prompt = if rest.is_empty() {
            text.to_string()
        } else {
            format!("{} {rest}", &found[1])
        };
        return Some(if moving {
            Request::Video(prompt)
        } else {
            Request::Picture(prompt)
        });
    }
    DRAW.captures(text)
        .map(|found| Request::Drawing(found[1].trim().to_string()))
}

// ---------- Painting ----------

pub struct Painter {
    pub binary: PathBuf,
    pub log: PathBuf,
    pub folder: PathBuf,
}

impl Painter {
    pub async fn paint(
        &self,
        hw: &Hardware,
        library: &Library,
        model: &Installed,
        prompt: &str,
        stopped: impl Fn() -> bool,
        progress: impl Fn(u32, u32),
    ) -> Result<Option<Picture>, String> {
        let files = library.paths(model)?;
        let recipe = recipe(&model.id);
        if files.len() != recipe.parts.len() {
            return Err(format!(
                "{} is incomplete. Delete it and install it again.",
                model.name
            ));
        }
        let failed = |e: std::io::Error| format!("Couldn't start the image engine: {e}");
        std::fs::create_dir_all(&self.folder).map_err(failed)?;
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_millis() as u64);
        let name = format!(
            "{now}.{}",
            if recipe.clip.is_some() { "webm" } else { "png" }
        );
        let output = self.folder.join(&name);
        // A file keeps the prompt out of the process list and free of quoting trouble.
        let description = self.folder.join(format!("{now}.txt"));
        std::fs::write(&description, prompt).map_err(failed)?;
        let total = recipe.steps;

        let mut command = Command::new(&self.binary);
        for (part, file) in recipe.parts.iter().zip(&files) {
            command.arg(part).arg(file);
        }
        let (width, height) = match &recipe.clip {
            Some(clip) => {
                command
                    .args(["--mode", "vid_gen"])
                    .args(["--video-frames", &clip.frames.to_string()])
                    .args(["--fps", &clip.fps.to_string()])
                    // Turning the result into frames needs the most memory, so do it in tiles.
                    .args(["--vae-tiling", "--vae-tile-size", "256x256"])
                    .args(["--flash-attn", "off,diffusion=on"])
                    // Leaves 1 GB for the screen and other apps.
                    .args(["--max-vram", "-1"]);
                (clip.width, clip.height)
            }
            None => (compat::picture_side(hw), compat::picture_side(hw)),
        };
        command
            .arg("--prompt-file")
            .arg(&description)
            .arg("--output")
            .arg(&output)
            .args(recipe.settings)
            .args(["--steps", &total.to_string()])
            .args(["--width", &width.to_string()])
            .args(["--height", &height.to_string()])
            .args(["--seed", &(now % 2_147_483_647).to_string()])
            .args(["--offload-to-cpu", "--mmap"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(std::fs::File::create(&self.log).map_err(failed)?)
            .kill_on_drop(true);
        platform::prepare_command(&mut command);
        let mut child = command.spawn().map_err(failed)?;
        let _guard = ChildGuard::attach(&child);
        let mut stdout = child
            .stdout
            .take()
            .ok_or("Couldn't start the image engine")?;

        progress(0, total);
        let mut tail = String::new();
        let mut buffer = [0u8; 4096];
        let done = loop {
            tokio::select! {
                read = stdout.read(&mut buffer) => match read {
                    Ok(n) if n > 0 => {
                        tail.push_str(&String::from_utf8_lossy(&buffer[..n]));
                        if let Some(step) = latest_step(&tail, total) {
                            progress(step, total);
                        }
                        let keep = tail.char_indices().rev().nth(400).map_or(0, |(i, _)| i);
                        tail.drain(..keep);
                    }
                    _ => break true,
                },
                _ = tokio::time::sleep(std::time::Duration::from_millis(100)) => if stopped() {
                    break false;
                },
            }
        };
        if !done {
            let _ = child.kill().await;
        }
        let status = child.wait().await;
        let _ = std::fs::remove_file(&description);
        if !done {
            let _ = std::fs::remove_file(&output);
            return Ok(None);
        }
        if !status.is_ok_and(|s| s.success()) || !output.exists() {
            return Err(format!(
                "{} couldn't make that {}. Close other apps to free up memory, then try again.",
                model.name,
                if recipe.clip.is_some() {
                    "video"
                } else {
                    "picture"
                }
            ));
        }
        Ok(Some(Picture {
            file: name,
            prompt: prompt.into(),
            model: model.name.clone(),
        }))
    }
}

/// The engine redraws a line such as `|=====>    | 3/8 - 5.21s/it`.
fn latest_step(output: &str, total: u32) -> Option<u32> {
    static STEP: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\|\s*(\d+)/(\d+)\s*-").unwrap());
    STEP.captures_iter(output)
        .filter(|c| c[2].parse() == Ok(total))
        .last()
        .and_then(|c| c[1].parse().ok())
}

/// Removes prompts left behind if runbn was closed by force while making a picture.
pub fn clear_leftovers(folder: &Path) {
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        if entry.path().extension().is_some_and(|e| e == "txt") {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// Picture names come from messages, so make sure they stay inside the pictures folder.
pub fn picture_path(folder: &Path, file: &str) -> Option<PathBuf> {
    let stem = file
        .strip_suffix(".png")
        .or_else(|| file.strip_suffix(".webm"))?;
    (!stem.is_empty() && stem.chars().all(|c| c.is_ascii_digit())).then(|| folder.join(file))
}

/// First and last byte of a request such as `bytes=0-499`, `bytes=500-` or `bytes=-200`.
pub fn part(range: &str, length: usize) -> Option<(usize, usize)> {
    let (from, to) = range.strip_prefix("bytes=")?.split_once('-')?;
    let last = length.checked_sub(1)?;
    let (from, to) = match (from.parse::<usize>(), to.parse::<usize>()) {
        (Ok(from), Ok(to)) => (from, to.min(last)),
        (Ok(from), Err(_)) if to.is_empty() => (from, last),
        (Err(_), Ok(count)) if from.is_empty() => (length.saturating_sub(count), last),
        _ => return None,
    };
    (from <= to).then_some((from, to))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(role: &str, content: &str) -> Message {
        Message::new(role, content)
    }

    fn said(text: &str) -> Vec<Message> {
        vec![message("user", text)]
    }

    #[test]
    fn plain_requests_are_recognised() {
        for (text, prompt) in [
            ("Generate a photo of a mountain", "photo of a mountain"),
            (
                "can you make me an image of a red car at night?",
                "image of a red car at night?",
            ),
            (
                "I want a picture of my dog as a king",
                "picture of my dog as a king",
            ),
            ("create a watercolor painting of Paris", "painting of Paris"),
        ] {
            assert_eq!(
                request(&said(text)),
                Some(Request::Picture(prompt.into())),
                "{text}"
            );
        }
        assert_eq!(
            request(&said("Please draw a cat")),
            Some(Request::Drawing("a cat".into()))
        );
    }

    #[test]
    fn other_messages_are_left_to_the_chat_model() {
        for text in [
            "Hello",
            "Which model can generate images?",
            "How do I make a picture frame?",
            "Make an SVG image of a star",
            "Create an animation with a picture of a ball",
            "Draw a flowchart of a login",
            "What conclusions can you draw from this?",
            "Write a story about a photographer",
        ] {
            assert_eq!(request(&said(text)), None, "{text}");
        }
    }

    #[test]
    fn videos_are_told_apart_from_pictures() {
        for (text, prompt) in [
            (
                "Make a video of a fox in the snow",
                "video of a fox in the snow",
            ),
            (
                "can you create a short clip of waves at sunset",
                "clip of waves at sunset",
            ),
            (
                "generate a video of a painting coming to life",
                "video of a painting coming to life",
            ),
        ] {
            assert_eq!(
                request(&said(text)),
                Some(Request::Video(prompt.into())),
                "{text}"
            );
        }
        assert_eq!(
            request(&said("Make a photo of a man filming a video")),
            Some(Request::Picture("photo of a man filming a video".into()))
        );
        for text in [
            "Write a script for a video about cats",
            "I need a title for my video",
            "Which model can make videos?",
            "Make a list of film ideas",
            "Create a video player in HTML",
        ] {
            assert_eq!(request(&said(text)), None, "{text}");
        }
    }

    #[test]
    fn follow_ups_to_a_video_make_a_video() {
        let mut answer = message("assistant", "");
        answer.picture = Some(Picture {
            file: "1.webm".into(),
            prompt: "video of a cat".into(),
            model: "W".into(),
        });
        let chat = |text: &str| {
            vec![
                message("user", "video of a cat"),
                answer.clone(),
                message("user", text),
            ]
        };
        assert_eq!(
            request(&chat("another one")),
            Some(Request::Video("video of a cat".into()))
        );
        assert_eq!(
            request(&chat("make it slower")),
            Some(Request::Video("video of a cat. make it slower".into()))
        );
    }

    #[test]
    fn every_model_has_the_files_its_recipe_needs() {
        for model in models() {
            let files = &model.variants[0].files;
            assert_eq!(files.len(), recipe(&model.id).parts.len(), "{}", model.id);
            assert_eq!(
                recipe(&model.id).clip.is_some(),
                model.categories == [VIDEO],
                "{}",
                model.id
            );
            assert!(files
                .iter()
                .all(|f| f.sha256.as_ref().is_some_and(|h| h.len() == 64)));
            // They all land in one folder.
            let mut names: Vec<_> = files.iter().map(|f| f.path.rsplit('/').next()).collect();
            names.sort();
            names.dedup();
            assert_eq!(names.len(), files.len(), "{}", model.id);
        }
    }

    #[test]
    fn follow_ups_build_on_the_last_picture() {
        let chat = |text: &str| {
            let mut answer = message("assistant", "");
            answer.picture = Some(Picture {
                file: "1.png".into(),
                prompt: "photo of a cat".into(),
                model: "Z".into(),
            });
            vec![
                message("user", "photo of a cat"),
                answer,
                message("user", text),
            ]
        };
        assert_eq!(
            request(&chat("another one")),
            Some(Request::Picture("photo of a cat".into()))
        );
        assert_eq!(
            request(&chat("make it black")),
            Some(Request::Picture("photo of a cat. make it black".into()))
        );
        assert_eq!(request(&chat("Thanks! Tell me about cats")), None);
    }

    #[test]
    fn progress_is_read_from_the_engine() {
        assert_eq!(
            latest_step("| 1/8 - 5s/it\r  |===>  | 2/8 - 5.2s/it", 8),
            Some(2)
        );
        assert_eq!(latest_step("loading |####| 400/453 - 1GB/s", 8), None);
    }

    #[test]
    fn leftover_prompts_are_removed_but_pictures_stay() {
        let dir = std::env::temp_dir().join(format!("runbn-pictures-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("1.txt"), "a cat").unwrap();
        std::fs::write(dir.join("1.png"), "").unwrap();
        clear_leftovers(&dir);
        assert!(!dir.join("1.txt").exists() && dir.join("1.png").exists());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn players_can_ask_for_part_of_a_video() {
        assert_eq!(part("bytes=0-", 100), Some((0, 99)));
        assert_eq!(part("bytes=10-19", 100), Some((10, 19)));
        assert_eq!(part("bytes=90-500", 100), Some((90, 99)));
        assert_eq!(part("bytes=-5", 100), Some((95, 99)));
        for bad in [
            "bytes=100-",
            "bytes=5-1",
            "bytes=a-b",
            "bytes=0-1,5-6",
            "0-5",
        ] {
            assert_eq!(part(bad, 100), None, "{bad}");
        }
        assert_eq!(part("bytes=0-", 0), None);
    }

    #[test]
    fn picture_names_cannot_escape() {
        assert!(picture_path(Path::new("x"), "123.png").is_some());
        assert!(picture_path(Path::new("x"), "123.webm").is_some());
        for bad in ["../1.png", "a.png", ".png", "1.txt", "1/2.png"] {
            assert!(picture_path(Path::new("x"), bad).is_none(), "{bad}");
        }
    }
}
