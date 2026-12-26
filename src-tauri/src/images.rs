//! Making pictures: which image models runbn offers, spotting when someone wants a picture,
//! and running the image engine. Each picture is one short-lived background process, so the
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
/// Both models below read prompts with this text model.
const READER: (&str, &str, u64, &str) = (
    "unsloth/Qwen3-4B-GGUF",
    "Qwen3-4B-Q4_K_M.gguf",
    2_497_281_312,
    "f6f851777709861056efcdad3af01da38b31223a3ba26e61a4f8bf3a2195813a",
);

/// Image models come as three matching files from different places, so unlike chat models they
/// are listed by hand. Files are in the order the engine needs: painter, reader, decoder.
pub fn models() -> Vec<Model> {
    let file = |(repo, path, size, sha256): (&str, &str, u64, &str)| ModelFile {
        repo: Some(repo.into()),
        path: path.into(),
        size,
        sha256: Some(sha256.into()),
    };
    let model = |id: &str,
                 name: &str,
                 creator: &str,
                 about: &str,
                 created: &str,
                 params,
                 painter,
                 decoder| {
        let files = vec![file(painter), file(READER), file(decoder)];
        Model {
            id: id.into(),
            name: name.into(),
            creator: creator.into(),
            description: about.into(),
            categories: vec![CATEGORY.into()],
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
            "Makes realistic photos and art from a description, and can write words in pictures.",
            "2025-11-27",
            6_000_000_000,
            (
                "leejet/Z-Image-Turbo-GGUF",
                "z_image_turbo-Q4_K.gguf",
                3_864_250_304,
                "14b375ab4f226bc5378f68f37e899ef3c2242b8541e61e2bc1aff40976086fbd",
            ),
            (
                "Comfy-Org/z_image_turbo",
                "split_files/vae/ae.safetensors",
                335_304_388,
                "afc8e28272cd15db3919bacdb6918ce9c1ed22e96cb12c4d5ed0fba823529e38",
            ),
        ),
        model(
            "leejet/FLUX.2-klein-4B-GGUF",
            "FLUX.2 Klein 4B",
            "Black Forest Labs",
            "Makes photos and art from a description. A smaller download that needs fewer steps.",
            "2026-01-15",
            4_000_000_000,
            (
                "leejet/FLUX.2-klein-4B-GGUF",
                "flux-2-klein-4b-Q4_0.gguf",
                2_460_378_560,
                "d1023499ef3f2f82ff7c50e6778495195c1b6cc34835741778868428111f9ff4",
            ),
            (
                "Comfy-Org/flux2-klein-4B",
                "split_files/vae/flux2-vae.safetensors",
                336_211_292,
                "868fe7b343cc8f3a19dbcfcafbc3d5f888802be3f89bd81b65b3621a066ce8f3",
            ),
        ),
    ]
}

fn steps(id: &str) -> u32 {
    if id.contains("klein") {
        4
    } else {
        8
    }
}

// ---------- Spotting requests ----------

static NOT_A_PICTURE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(svg|html|css|code|animat\w*|game|web ?(site|page)|charts?|graphs?|diagrams?|flowcharts?|prompts?|explain|describe|how|what|which|why|model|models|conclusions?|documents?|docx?|word file|pdf|excel|xlsx|spreadsheets?|letter|contract|report|essay|cv|resume|invoice|presentations?|slides?|powerpoint|pptx)\b").unwrap()
});
static PICTURE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?is)\b(?:generate|create|make|draw|paint|design|render|produce|show me|give me|want|need|imagine)\b.{0,40}?\b((?:image|picture|photo(?:graph)?|pic|portrait|wallpaper|painting|illustration|artwork|poster|drawing)s?)\b(.*)").unwrap()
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
    /// "Draw a cat": best painted, but a chat model can sketch it in code.
    Drawing(String),
}

/// Recognises plain requests for a picture without involving a model, so even the smallest
/// chat models hand them over reliably. Returns what to paint.
pub fn request(messages: &[Message]) -> Option<Request> {
    let (last, earlier) = messages.split_last()?;
    if !last.files.is_empty() {
        return None;
    }
    let text = last.content.trim();
    if let Some(previous) = earlier.last().and_then(|m| m.picture.as_ref()) {
        if AGAIN.is_match(text) {
            return Some(Request::Picture(previous.prompt.clone()));
        }
        if text.len() < 160 && CHANGE.is_match(text) && !NOT_A_PICTURE.is_match(text) {
            return Some(Request::Picture(format!("{}. {text}", previous.prompt)));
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
    if let Some(found) = PICTURE.captures(text) {
        let rest = found[2].trim();
        let prompt = if rest.is_empty() {
            text.to_string()
        } else {
            format!("{} {rest}", &found[1])
        };
        return Some(Request::Picture(prompt));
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
        let [painter, reader, decoder] = files.as_slice() else {
            return Err(format!(
                "{} is incomplete. Delete it and install it again.",
                model.name
            ));
        };
        let failed = |e: std::io::Error| format!("Couldn't start the image engine: {e}");
        std::fs::create_dir_all(&self.folder).map_err(failed)?;
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_millis() as u64);
        let output = self.folder.join(format!("{now}.png"));
        // A file keeps the prompt out of the process list and free of quoting trouble.
        let description = self.folder.join(format!("{now}.txt"));
        std::fs::write(&description, prompt).map_err(failed)?;
        let side = compat::picture_side(hw).to_string();
        let total = steps(&model.id);

        let mut command = Command::new(&self.binary);
        command
            .arg("--diffusion-model")
            .arg(painter)
            .arg("--llm")
            .arg(reader)
            .arg("--vae")
            .arg(decoder)
            .arg("--prompt-file")
            .arg(&description)
            .arg("--output")
            .arg(&output)
            .args(["--cfg-scale", "1.0", "--steps", &total.to_string()])
            .args(["--width", &side, "--height", &side])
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
                "{} couldn't make that picture. Close other apps to free up memory, then try again.",
                model.name
            ));
        }
        Ok(Some(Picture {
            file: format!("{now}.png"),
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
    let stem = file.strip_suffix(".png")?;
    (!stem.is_empty() && stem.chars().all(|c| c.is_ascii_digit())).then(|| folder.join(file))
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
    fn picture_names_cannot_escape() {
        assert!(picture_path(Path::new("x"), "123.png").is_some());
        for bad in ["../1.png", "a.png", ".png", "1.txt", "1/2.png"] {
            assert!(picture_path(Path::new("x"), bad).is_none(), "{bad}");
        }
    }
}
