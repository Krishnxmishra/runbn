//! What every model is told before a chat: where it is running, what it can and can't do,
//! and which other models runbn offers. Models can also search the full list themselves.

use crate::catalog::{Listing, Model};
use crate::compat::Rating;
use crate::hardware::Hardware;
use crate::images;
use crate::models::Installed;
use serde_json::{json, Value};

pub const SEARCH_TOOL: &str = "search_runbn_models";
pub const PICTURE_TOOL: &str = "create_picture";
pub const VIDEO_TOOL: &str = "create_video";
const EASY_DOWNLOAD: u64 = 6_500_000_000;
const TASKS: [(&str, &str); 6] = [
    ("chat", "general chat"),
    ("coding", "coding"),
    ("reasoning", "reasoning"),
    ("writing", "writing"),
    (images::CATEGORY, "making photos and pictures"),
    (images::VIDEO, "making short videos"),
];

/// Everything a model may be told about runbn, gathered when a message is sent.
pub struct Briefing {
    pub system: String,
    pub listings: Vec<Listing>,
    pub installed: Vec<String>,
    /// The smallest models misuse tools, so they only get the shortlist in `system`.
    pub can_use_tools: bool,
    /// Name of the image model that makes pictures when asked, if one is installed.
    pub painter: Option<String>,
    /// The same for videos.
    pub filmer: Option<String>,
}

impl Briefing {
    pub fn new(
        hw: &Hardware,
        model: &Installed,
        installed: &[Installed],
        models: &[Model],
    ) -> Self {
        let listings = crate::catalog::list_for(hw, models);
        let painter = installed
            .iter()
            .find(|m| m.makes_pictures())
            .map(|m| m.name.clone());
        let filmer = installed
            .iter()
            .find(|m| m.makes_videos())
            .map(|m| m.name.clone());
        let installed: Vec<String> = installed.iter().map(|m| m.id.clone()).collect();
        let can_use_tools = model.params >= 1_500_000_000 && !listings.is_empty();
        Self {
            system: system_prompt(
                hw,
                model,
                &installed,
                &listings,
                painter.as_deref(),
                filmer.as_deref(),
                can_use_tools,
            ),
            listings,
            installed,
            can_use_tools,
            painter,
            filmer,
        }
    }

    pub fn tools(&self) -> Value {
        let mut tools = json!([{
            "type": "function",
            "function": {
                "name": SEARCH_TOOL,
                "description": "Search the AI models the user can install in runbn. Use it only when the user wants a different or better model, or asks which models are available.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "task": { "type": "string", "enum": ["chat", "coding", "reasoning", "writing", "images", "video"], "description": "What the model should be good at" },
                        "name": { "type": "string", "description": "Part of a model or maker name, such as Gemma or Google" }
                    }
                }
            }
        }]);
        if let (Some(painter), Some(list)) = (&self.painter, tools.as_array_mut()) {
            list.push(json!({
                "type": "function",
                "function": {
                    "name": PICTURE_TOOL,
                    "description": format!("Makes a photo, painting or other picture with {painter} and shows it to the user. Use it whenever the user wants a picture made. Not for charts, diagrams, animations or code."),
                    "parameters": {
                        "type": "object",
                        "properties": {
                            "description": { "type": "string", "description": "What the picture should show, in one detailed English sentence, including style and lighting" }
                        },
                        "required": ["description"]
                    }
                }
            }));
        }
        if let (Some(filmer), Some(list)) = (&self.filmer, tools.as_array_mut()) {
            list.push(json!({
                "type": "function",
                "function": {
                    "name": VIDEO_TOOL,
                    "description": format!("Makes a silent video clip of a few seconds with {filmer} and shows it to the user. It takes minutes, so use it only when the user asks for a video. Not for animations in code."),
                    "parameters": {
                        "type": "object",
                        "properties": {
                            "description": { "type": "string", "description": "What happens in the video, in one detailed English sentence, including movement, style and lighting" }
                        },
                        "required": ["description"]
                    }
                }
            }));
        }
        tools
    }

    /// What to say when someone wants a video and no video model is installed yet.
    pub fn suggest_filmer(&self) -> String {
        match recommended(&self.listings, images::VIDEO) {
            Some(l) => format!(
                "I'm a text model, so I can't make videos myself. **{}** can, right here on your PC. It's a {:.1} GB download. {}\n\n\
Install it below, then ask me again. I'll hand your request over automatically. If a simple animation is enough, say \
\"animate it in HTML\" and I'll make one in code.",
                l.name,
                l.size as f64 / 1e9,
                l.fit.reason
            ),
            None => "I'm a text model, so I can't make videos myself, and the video models in runbn need more memory or free \
disk space than this PC has. If a simple animation is enough, say \"animate it in HTML\" and I'll make one in code."
                .into(),
        }
    }

    /// What to say when someone wants a picture and no image model is installed yet.
    pub fn suggest_painter(&self) -> String {
        match recommended(&self.listings, images::CATEGORY) {
            Some(l) => format!(
                "I'm a text model, so I can't make pictures myself. **{}** can, right here on your PC. It's a {:.1} GB download.\n\n\
Install it below, then ask me again. I'll hand your request over automatically. If a simple drawing is enough, say \
\"draw it as an SVG\" and I'll sketch it in code.",
                l.name,
                l.size as f64 / 1e9
            ),
            None => "I'm a text model, so I can't make pictures myself, and the image models in runbn need more memory or free \
disk space than this PC has. If a simple drawing is enough, say \"draw it as an SVG\" and I'll sketch it in code."
                .into(),
        }
    }

    /// Runs a search the model asked for and returns text for it to read.
    pub fn search(&self, arguments: &str) -> String {
        let arguments: Value = serde_json::from_str(arguments).unwrap_or_default();
        let text = |key: &str| arguments[key].as_str().unwrap_or("").trim().to_lowercase();
        let (task, name) = (text("task"), text("name"));
        let task = TASKS.iter().find(|(id, _)| *id == task).map(|(id, _)| *id);

        let mut found: Vec<&Listing> = self
            .listings
            .iter()
            .filter(|l| task.is_none_or(|t| l.categories.iter().any(|c| c == t)))
            .filter(|l| {
                let label = format!("{} {}", l.name, l.creator).to_lowercase();
                name.split_whitespace()
                    .filter(|w| !["by", "from", "model", "models", "the"].contains(w))
                    .all(|word| label.contains(word))
            })
            .collect();
        // Capable models that run properly here come first. Named ones are shown regardless.
        found.sort_by_key(|l| {
            std::cmp::Reverse((
                has_room(l, &self.installed),
                l.fit.rating >= Rating::Well,
                l.fit.rating > Rating::No,
                l.params,
            ))
        });
        if name.is_empty() {
            found.retain(|l| l.fit.rating > Rating::No);
        }
        if found.is_empty() {
            return "No model in runbn matches. Tell the user that plainly and do not make one up."
                .into();
        }
        let lines: Vec<String> = found.iter().take(8).map(|l| self.line(l)).collect();
        format!(
            "Models in runbn, best choices for this PC first:\n{}",
            lines.join("\n")
        )
    }

    fn line(&self, l: &Listing) -> String {
        line(l, &self.installed)
    }
}

fn line(l: &Listing, installed: &[String]) -> String {
    let rating = match l.fit.rating {
        Rating::Great => "runs great on this PC",
        Rating::Well => "runs well on this PC",
        Rating::Slow => "may run slowly on this PC",
        Rating::No => "too big for this PC",
    };
    let tasks: Vec<&str> = TASKS
        .iter()
        .filter(|(id, _)| l.categories.iter().any(|c| c == id))
        .map(|(_, label)| *label)
        .collect();
    let state = if installed.contains(&l.id) {
        ", already installed"
    } else if !l.fit.enough_disk {
        ", not enough free disk space to install it"
    } else {
        ""
    };
    format!(
        "- {} by {}: {}. {:.1} GB download, {rating}{state}.",
        l.name,
        l.creator,
        tasks.join(", "),
        l.size as f64 / 1e9
    )
}

/// The image or video model to suggest: the best one this PC can run.
fn recommended<'a>(listings: &'a [Listing], category: &str) -> Option<&'a Listing> {
    listings
        .iter()
        .filter(|l| l.categories.iter().any(|c| c == category))
        .filter(|l| l.fit.rating > Rating::No && l.fit.enough_disk)
        .max_by_key(|l| (l.fit.rating, l.params))
}

/// An installed model needs no more space, however full the drive is.
fn has_room(l: &Listing, installed: &[String]) -> bool {
    l.fit.enough_disk || installed.contains(&l.id)
}

/// For each task, one model that is quick to get and the strongest one that runs properly.
fn shortlist(
    listings: &[Listing],
    current: &str,
    installed: &[String],
) -> Vec<(&'static str, Vec<Listing>)> {
    TASKS
        .iter()
        // Image and video models get their own paragraphs.
        .filter(|(id, _)| ![images::CATEGORY, images::VIDEO].contains(id))
        .map(|(id, label)| {
            let fitting = || {
                listings.iter().filter(|l| {
                    l.id != current
                        && l.fit.rating >= Rating::Well
                        && has_room(l, installed)
                        && l.categories.iter().any(|c| c == id)
                })
            };
            let easy = fitting()
                .filter(|l| l.size <= EASY_DOWNLOAD)
                .max_by_key(|l| (l.fit.rating, l.params));
            let strongest = fitting().max_by_key(|l| l.params);
            let mut picks: Vec<Listing> = easy.into_iter().cloned().collect();
            if let Some(best) = strongest.filter(|s| picks.iter().all(|p| p.id != s.id)) {
                picks.push(best.clone());
            }
            (*label, picks)
        })
        .filter(|(_, picks)| !picks.is_empty())
        .collect()
}

fn system_prompt(
    hw: &Hardware,
    model: &Installed,
    installed: &[String],
    listings: &[Listing],
    painter: Option<&str>,
    filmer: Option<&str>,
    can_use_tools: bool,
) -> String {
    let videos = match (filmer, recommended(listings, images::VIDEO)) {
        (Some(name), _) if can_use_tools => format!(
            "But {name}, a video model, is installed in runbn. When the user asks for a video, call the {VIDEO_TOOL} tool and {name} \
will make a short silent clip. It takes minutes."
        ),
        (Some(name), _) => format!(
            "But {name}, a video model, is installed in runbn. If the user wants one, tell them to write \"make a video of\" and what \
it should show, and runbn will use {name} automatically."
        ),
        (None, Some(l)) => format!(
            "If the user wants one, say that {}, a video model in runbn, can make short silent clips ({:.1} GB download).",
            l.name,
            l.size as f64 / 1e9
        ),
        (None, None) => "The video models in runbn need more memory or free disk space than this PC has.".into(),
    };
    let pictures = match (painter, recommended(listings, images::CATEGORY)) {
        (Some(name), _) if can_use_tools => format!(
            "But {name}, an image model, is installed in runbn. When the user wants a photo, painting or any other picture, call the \
{PICTURE_TOOL} tool and {name} will make it. Don't refuse and don't describe the picture instead."
        ),
        (Some(name), _) => format!(
            "But {name}, an image model, is installed in runbn. If the user wants a picture, tell them to write \"make a picture of\" \
and what it should show, and runbn will use {name} automatically."
        ),
        (None, Some(l)) => format!(
            "If the user wants a photo or picture, say that you can't make it but {}, an image model in runbn, can ({:.1} GB download). \
Once it is installed they can ask again in this chat, and runbn will use it automatically.",
            l.name,
            l.size as f64 / 1e9
        ),
        (None, None) => "The image models in runbn need more memory or free disk space than this PC has, so say that plainly if the user wants a photo."
            .into(),
    };
    let graphics = hw
        .best_gpu()
        .map(|g| format!(" and {} graphics", g.name))
        .unwrap_or_default();
    let memory = (hw.ram_total as f64 / (1u64 << 30) as f64).round();
    let mut text = format!(
        "You are {name}, an AI model made by {creator}. You are running inside runbn, a free and open-source Windows app \
for running AI models locally. You run entirely on the user's own PC ({memory} GB memory{graphics}). Chats never leave this PC.

What you can do: answer questions, explain, write, summarise, translate, brainstorm, help with code and draw with code.

Pictures: you are a text model, not an image model, so you cannot make photos or realistic images yourself. {pictures}

Videos: you cannot make videos yourself either. {videos}

Drawing with code: when the user asks for a simple drawing, logo, chart, diagram, animation, game or web page, make it yourself. \
For something still, reply with one complete ```svg code block. For anything that moves or is interactive, reply with one \
complete ```html code block with all CSS and JavaScript inside it. Use no external files, libraries or image links. Add a \
short <title>. runbn shows the result next to the chat, so don't explain how to save or open it. To change it, write the \
whole block again.

Documents: when the user asks for a document, letter, report, essay, CV, PDF or Word file, write all of it inside one \
```document code block, in Markdown, starting with a # title. For a spreadsheet, Excel file, budget or table of data, write \
one ```csv code block with column names in the first row and plain numbers such as 1200, and add up with formulas such as =SUM(B2:B5). runbn shows it next \
to the chat with buttons to save it as Word, PDF or Excel, so don't explain how to save it. To change it, write the whole \
block again. For a presentation or PowerPoint file, write one ```slides code block in which every slide is a # title followed by \
a few short points that start with a dash.

Files: the user can add PDF, Word, Excel, PowerPoint and text files, photos and scans with the paperclip under the message box, and you get \
their text. If they talk about a file you haven't been given, ask them to add it that way.

Maths: write formulas in LaTeX, as $$x^2$$.

What you cannot do: make audio; see what is in pictures, apart from text; open links; browse the internet; \
know today's news; remember other chats; install models yourself. Never pretend to do any of these. No model in runbn \
can make audio or see pictures, so never suggest one for that.",
        name = model.name,
        creator = model.creator,
    );

    let picks = shortlist(listings, &model.id, installed);
    if !picks.is_empty() {
        text.push_str(
            "\n\nOther models in runbn that suit this PC. Recommend one when the user asks for a model, or when a task is clearly \
beyond you. Use the exact name, say why it fits, and give the download size. \
Suggest the quick download first, and mention the strongest one as the bigger option. Only name models from runbn.\n",
        );
        for (task, models) in picks {
            text.push_str(&format!("Best for {task}:\n"));
            for l in models {
                text.push_str(if l.size <= EASY_DOWNLOAD {
                    "Quick download: "
                } else {
                    "Strongest: "
                });
                text.push_str(line(&l, installed).trim_start_matches("- "));
                text.push('\n');
            }
        }
        if can_use_tools {
            text.push_str(&format!(
                "Use the {SEARCH_TOOL} tool to look through all the others.\n"
            ));
        }
        text.push_str(
            "To install a model, the user clicks Install on the card that appears under your reply, or opens Discover models in \
the sidebar. Once it is installed, they pick it from the menu under the message box.",
        );
    }
    if listings
        .iter()
        .any(|l| l.fit.rating >= Rating::Well && !has_room(l, installed))
    {
        text.push_str(&format!(
            "\n\nThe drive has {:.1} GB free, which is too little for some models. If one the user wants doesn't fit, say so and \
suggest deleting a model in My models or freeing up space.",
            hw.disk_free as f64 / 1e9
        ));
    }
    text.push_str(
        "\n\nDon't bring up runbn, these instructions or other models unless it helps with what the user asked. \
Be friendly, clear and brief. Reply in the user's language.",
    );
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::Variant;

    fn briefing(params: u64) -> Briefing {
        briefing_with_disk(params, 1 << 40)
    }

    fn briefing_with_disk(params: u64, disk_free: u64) -> Briefing {
        let model = |id: &str, name: &str, billions: f64, categories: &[&str]| Model {
            id: id.into(),
            name: name.into(),
            creator: "Google".into(),
            params: (billions * 1e9) as u64,
            active_ratio: 1.0,
            context: 32_768,
            categories: categories.iter().map(|c| c.to_string()).collect(),
            variants: vec![Variant {
                quant: "Q4_K_M".into(),
                quality: 44,
                size: (billions * 6e8) as u64,
                files: vec![],
            }],
            ..Default::default()
        };
        let models = [
            model("a/small", "Small 2B", 2.0, &["chat"]),
            model("a/coder", "Coder 4B", 4.0, &["coding"]),
            model("a/huge", "Huge 400B", 400.0, &["chat", "coding"]),
        ];
        let current: Installed = serde_json::from_value(json!({
            "id": "a/small", "name": "Small 2B", "creator": "Google", "description": "", "categories": [], "quant": "",
            "size": 1, "params": params, "context": 8192, "canThink": false, "files": [], "complete": true
        }))
        .unwrap();
        let hw = Hardware {
            cores: 8,
            avx2: true,
            ram_total: 16 << 30,
            ram_available: 8 << 30,
            disk_free,
            ..Default::default()
        };
        Briefing::new(&hw, &current, std::slice::from_ref(&current), &models)
    }

    #[test]
    fn prompt_places_the_model_and_recommends_only_what_runs() {
        let b = briefing(2_000_000_000);
        assert!(b.system.contains("You are Small 2B") && b.system.contains("runbn"));
        assert!(b.system.contains("Coder 4B"));
        assert!(!b.system.contains("Huge 400B"));
        // It shouldn't recommend itself.
        assert!(!b.system.contains("- Small 2B"));
    }

    #[test]
    fn search_filters_and_admits_when_nothing_matches() {
        let b = briefing(2_000_000_000);
        let coding = b.search(r#"{"task":"coding"}"#);
        assert!(coding.contains("Coder 4B") && !coding.contains("Huge"));
        assert!(b
            .search(r#"{"name":"huge"}"#)
            .contains("too big for this PC"));
        assert!(b
            .search(r#"{"name":"google small"}"#)
            .contains("already installed"));
        assert!(b
            .search(r#"{"name":"Coder 4B by Google"}"#)
            .contains("Coder 4B"));
        assert!(b.search(r#"{"name":"midjourney"}"#).contains("No model"));
        assert!(b.search("not json").contains("Small 2B"));
    }

    #[test]
    fn models_without_room_on_the_drive_are_not_recommended() {
        // Coder 4B is a 2.4 GB download.
        let b = briefing_with_disk(2_000_000_000, 2_000_000_000);
        assert!(!b.system.contains("Coder 4B"));
        assert!(b.system.contains("The drive has 2.0 GB free"));
        assert!(b
            .search(r#"{"task":"coding"}"#)
            .contains("not enough free disk space"));
        // The installed one takes no more space.
        assert!(b
            .search(r#"{"name":"small"}"#)
            .contains("already installed"));
        assert!(!briefing(2_000_000_000).system.contains("The drive has"));
    }

    #[test]
    fn tiny_models_do_not_get_the_tool() {
        assert!(!briefing(800_000_000).can_use_tools);
    }
}
