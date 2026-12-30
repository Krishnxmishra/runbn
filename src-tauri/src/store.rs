//! Plain JSON files on disk. Nothing here ever leaves the computer.

use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Message {
    pub role: String,
    pub content: String,
    /// What the model worked through before answering.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thinking: Option<String>,
    /// Set when the answer is a picture instead of words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picture: Option<Picture>,
    /// Files the user added to this message.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<Attachment>,
    /// The files were too long, so this answer is based on parts of them.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub partial: bool,
    /// The file made from this answer, by its name in the Downloads folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub saved: Option<String>,
}

impl Message {
    pub fn new(role: &str, content: impl Into<String>) -> Self {
        Self {
            role: role.into(),
            content: content.into(),
            thinking: None,
            picture: None,
            files: vec![],
            partial: false,
            saved: None,
        }
    }
}

/// A file someone added to a chat. Only its text is kept.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Attachment {
    pub name: String,
    pub text: String,
    /// The end is missing because the file is enormous.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cut: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Picture {
    /// File name in the pictures folder.
    pub file: String,
    pub prompt: String,
    pub model: String,
}

impl Picture {
    /// Videos are kept in the same place, and only differ in their file type.
    pub fn moves(&self) -> bool {
        self.file.ends_with(".webm")
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Conversation {
    pub id: String,
    pub title: String,
    pub model_id: String,
    /// Milliseconds since 1970.
    pub updated: u64,
    #[serde(default)]
    pub messages: Vec<Message>,
}

/// Writes to a temporary file first, so a crash can't leave half a file behind.
pub fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    let fail = |e: std::io::Error| format!("Couldn't save to disk: {e}");
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(fail)?;
    }
    let temporary = path.with_extension("tmp");
    std::fs::write(
        &temporary,
        serde_json::to_vec(value).map_err(|e| e.to_string())?,
    )
    .map_err(fail)?;
    std::fs::rename(&temporary, path).map_err(fail)
}

pub fn read_json<T: DeserializeOwned>(path: &Path) -> Option<T> {
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

fn file(dir: &Path, id: &str) -> Result<PathBuf, String> {
    let valid = !id.is_empty()
        && id.len() <= 64
        && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    valid
        .then(|| dir.join(format!("{id}.json")))
        .ok_or_else(|| "Unknown conversation".into())
}

/// All conversations without their messages, latest first.
pub fn list(dir: &Path) -> Vec<Conversation> {
    let mut all: Vec<Conversation> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
        .filter_map(|e| read_json::<Conversation>(&e.path()))
        .map(|c| Conversation {
            messages: vec![],
            ..c
        })
        .collect();
    all.sort_by_key(|c| std::cmp::Reverse(c.updated));
    all
}

pub fn load(dir: &Path, id: &str) -> Result<Conversation, String> {
    read_json(&file(dir, id)?).ok_or_else(|| "This conversation could not be opened.".into())
}

pub fn save(dir: &Path, conversation: &Conversation) -> Result<(), String> {
    write_json(&file(dir, &conversation.id)?, conversation)
}

pub fn delete(dir: &Path, id: &str) -> Result<(), String> {
    match std::fs::remove_file(file(dir, id)?) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Err(format!("Couldn't delete it: {e}"))
        }
        _ => Ok(()),
    }
}

/// Creates `name` in `folder`, adding a number if that name is taken.
pub fn save_new(folder: &Path, name: &str, content: &[u8]) -> Result<String, String> {
    let (stem, extension) = name.rsplit_once('.').unwrap_or((name, "html"));
    let stem: String = stem
        .chars()
        .filter(|c| c.is_alphanumeric() || " _-".contains(*c))
        .take(60)
        .collect();
    let stem = if stem.trim().is_empty() {
        "runbn"
    } else {
        stem.trim()
    };
    let extension = [
        "svg", "png", "webm", "docx", "pdf", "xlsx", "pptx", "md", "csv",
    ]
    .into_iter()
    .find(|e| *e == extension)
    .unwrap_or("html");
    for number in 1..1000 {
        let suffix = if number == 1 {
            String::new()
        } else {
            format!(" ({number})")
        };
        let file = format!("{stem}{suffix}.{extension}");
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(folder.join(&file))
        {
            Ok(mut output) => {
                use std::io::Write;
                return output
                    .write_all(content)
                    .map(|_| file)
                    .map_err(|e| format!("Couldn't save the file: {e}"));
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("Couldn't save the file: {e}")),
        }
    }
    Err("Couldn't find a free file name in Downloads.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conversations_round_trip() {
        let dir = std::env::temp_dir().join(format!("runbn-store-{}", std::process::id()));
        let mut chat = Conversation {
            id: "a-1".into(),
            title: "Hello".into(),
            model_id: "x/y".into(),
            updated: 1,
            messages: vec![Message::new("user", "Hi")],
        };
        save(&dir, &chat).unwrap();
        chat.id = "b-2".into();
        chat.updated = 2;
        save(&dir, &chat).unwrap();
        assert_eq!(
            list(&dir).iter().map(|c| c.id.as_str()).collect::<Vec<_>>(),
            ["b-2", "a-1"]
        );
        assert_eq!(load(&dir, "a-1").unwrap().messages[0].content, "Hi");
        delete(&dir, "a-1").unwrap();
        assert!(load(&dir, "a-1").is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn saved_files_never_overwrite_or_escape() {
        let dir = std::env::temp_dir().join(format!("runbn-save-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(save_new(&dir, "Sun.svg", b"a").unwrap(), "Sun.svg");
        assert_eq!(save_new(&dir, "Sun.svg", b"b").unwrap(), "Sun (2).svg");
        assert_eq!(std::fs::read_to_string(dir.join("Sun.svg")).unwrap(), "a");
        assert_eq!(save_new(&dir, "../../evil.exe", b"c").unwrap(), "evil.html");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn ids_cannot_escape_the_folder() {
        assert!(file(Path::new("x"), "../secret").is_err());
        assert!(file(Path::new("x"), "").is_err());
    }
}
