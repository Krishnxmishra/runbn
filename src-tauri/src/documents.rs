//! Turns what a model wrote into files other programs open: Excel workbooks and PDFs.
//! Word files are put together by the window (see src/lib/word.ts).

use crate::images::CHANGE;
use crate::store::Message;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

// ---------- Spotting requests ----------

static QUESTION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)^\W*(how|what|why|when|where|who|which|is|are|does|do|did|explain|tell me|should)\b",
    )
    .unwrap()
});
static MAKE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?is)\b(?:write|make|create|draft|generate|prepare|produce|build|compose|turn|convert|put|save|export|give me|need|want)\b(.{0,80}?)\b(?:(spreadsheets?|excel|xlsx|csv)|documents?|word (?:file|doc)|docx?|pdf|letter|report|essay|cv|resume|résumé|contract|proposal|invoice|agreement|handout|worksheet)\b").unwrap()
});
/// "Write an email about this report" is not a request for a report.
static ABOUT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(about|from|of|on|for|with|in|to|the|this|that|these|those|my|your|our|their)\s+(\w+\s+)?$").unwrap()
});
/// "Turn this into a PDF", "save it as a Word document".
static INTO: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\b(as|into|in|to)\s+(an?|one)\s+(\S+\s+)?$").unwrap());

/// "Convert this to pdf", "give me that in excel": the file is where it should end up.
static DESTINATION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?:as|in|into|to)\s+(?:an?\s+)?(?:(excel|xlsx|csv|spreadsheet)|pdf|docx|word(?:\s+(?:file|doc|document|format))?\s*(?:$|[.,!?]|please\b|and\b))").unwrap()
});

/// Questions about files, unlike "explain volcanoes as a PDF".
static HOW: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^\W*(what|why|when|where|who|which|is|are|does|do|did|don't|should)\b|\bhow (to|do|does|can|could|would|should)\b|^\W*how\b").unwrap()
});

/// The kind of file someone asked for by name.
#[derive(Serialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    Pdf,
    Word,
    Excel,
}

static FORMATS: LazyLock<[(Format, Regex); 3]> = LazyLock::new(|| {
    [
        (Format::Pdf, r"(?i)\bpdf\b"),
        (
            Format::Word,
            r"(?i)\b(?:docx?|word (?:file|doc|document|format)|(?:as|in|into|to) word)\b",
        ),
        (Format::Excel, r"(?i)\b(?:excel|xlsx|spreadsheet)\b"),
    ]
    .map(|(format, pattern)| (format, Regex::new(pattern).unwrap()))
});

fn named(text: &str) -> Option<Format> {
    let mut formats = FORMATS.iter();
    formats
        .find(|(_, name)| name.is_match(text))
        .map(|(format, _)| *format)
}

/// Words that only say "hand me what you just wrote as a file". With any other word in it, a
/// message asks for something new: "make it shorter, as a PDF".
const HANDING_OVER: &str = " a an the it this that these those them me my i we us you your to in into as of for and with on \
can could would will please pls plz ok okay now just also hey hi thanks thank so then \
make create generate convert turn put save export send give get have download prepare produce provide share want need like let \
pdf word docx doc excel xlsx spreadsheet file files document format version copy form \
above answer response reply text message output last previous whole entire same again back directly here ";

/// Verbs people mistype, and real words that only look like a typo of one.
const VERBS: [&str; 4] = ["generate", "create", "convert", "download"];
const NOT_TYPOS: [&str; 3] = ["concert", "covert", "crate"];

/// "Generte it in a pfd" is as clear as the correct spelling.
fn without_typos(text: &str) -> String {
    static WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[A-Za-z]+").unwrap());
    WORD.replace_all(text, |found: &regex::Captures| {
        let word = found[0].to_lowercase();
        if word == "pfd" {
            return "pdf".to_string();
        }
        VERBS
            .iter()
            .find(|verb| {
                !word.starts_with(**verb)
                    && !NOT_TYPOS.contains(&word.as_str())
                    && one_slip(&word, verb)
            })
            .map_or_else(|| found[0].to_string(), |verb| verb.to_string())
    })
    .into_owned()
}

/// True if one letter is missing, extra, wrong or swapped with the next.
fn one_slip(typed: &str, meant: &str) -> bool {
    let (a, b) = (typed.as_bytes(), meant.as_bytes());
    let start = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let (a, b) = (&a[start..], &b[start..]);
    // The first letter is nearly always right.
    start > 0
        && match a.len() as i64 - b.len() as i64 {
            0 => {
                a.len() > 1 && a[0] == b[1] && a[1] == b[0] && a[2..] == b[2..]
                    || !a.is_empty() && a[1..] == b[1..]
            }
            1 => a[1..] == *b,
            -1 => *a == b[1..],
            _ => false,
        }
}

/// The format, if a message only asks to hand over what is already there.
fn hand_over(text: &str) -> Option<Format> {
    if text.len() > 200 {
        return None;
    }
    let text = without_typos(text);
    let format = named(&text).or_else(|| {
        // "PDF please" names it, and so does "word?" on its own.
        (text.trim_matches(|c: char| !c.is_alphanumeric()))
            .eq_ignore_ascii_case("word")
            .then_some(Format::Word)
    })?;
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .all(|word| HANDING_OVER.contains(&format!(" {word} ")))
        .then_some(format)
}

/// When someone wants the last answer as a file, it only has to be copied. No model is involved,
/// so nothing gets lost, reworded or refused. Returns the answer to show, with the file in it.
pub fn ready_made(messages: &[Message]) -> Option<(Format, String)> {
    static BLOCK: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?m)^`{3,}(document|csv)\b").unwrap());
    let (last, earlier) = messages.split_last()?;
    if !last.files.is_empty() {
        return None;
    }
    let format = hand_over(last.content.trim())?;
    let mut before = earlier.len();
    while before > 0 {
        before -= 1;
        let answer = &earlier[before];
        if answer.role != "assistant" {
            continue;
        }
        let text = answer.content.trim();
        let block = BLOCK.captures(text).map(|found| found[1].to_string());
        // An earlier try at the same thing that went wrong ("I can't make PDFs") isn't what they mean.
        let failed_try = block.is_none()
            && before > 0
            && earlier[before - 1].role == "user"
            && hand_over(earlier[before - 1].content.trim()).is_some();
        if failed_try {
            continue;
        }
        if answer.picture.is_some() || text.is_empty() {
            return None;
        }
        return match (block.as_deref(), format) {
            // Only a table can become a spreadsheet by itself, and a table is no Word file.
            (Some("csv"), Format::Word) | (Some("document") | None, Format::Excel) => None,
            (Some(_), _) => Some((format, text.into())),
            (None, _) => {
                // Longer marks than any inside, so code in the answer doesn't end the document.
                let longest = text.split(|c| c != '`').map(str::len).max().unwrap_or(0);
                let marks = "`".repeat(longest.max(7) + 1);
                Some((format, format!("{marks}document\n{text}\n{marks}")))
            }
        };
    }
    None
}

/// The file to save by itself once the model has written it, if one was asked for by name.
pub fn wanted(messages: &[Message]) -> Option<Format> {
    let (last, earlier) = messages.split_last()?;
    match reminder(messages)? {
        CHANGED => named(&last.content).or_else(|| {
            let saved = earlier.last()?.saved.as_deref()?;
            Some(match saved.rsplit('.').next()? {
                "pdf" => Format::Pdf,
                "docx" => Format::Word,
                "xlsx" => Format::Excel,
                _ => return None,
            })
        }),
        TABLE => named(&without_typos(&last.content)).filter(|f| *f != Format::Word),
        _ => named(&without_typos(&last.content)).filter(|f| *f != Format::Excel),
    }
}

const DOCUMENT: &str = "\n\n(Write it as a file: your reply is one ```document code block that holds the complete text in Markdown and \
starts with a # title. You can do this, runbn turns the block into a Word or PDF file.)";
const TABLE: &str = "\n\n(Make it as a file: your reply is one ```csv code block, which runbn turns into an Excel file. Column names go in \
the first row, and every row has the same number of columns. Fill in sensible example values if none were given. Write plain \
numbers such as 1200, and work out totals with formulas such as =SUM(B2:B5). Keep it clear: one thing per row, few columns, totals in the last row.)";

/// Holds a model to the format of a file: a title and text, or rows of a table, and nothing else.
pub fn grammar(reminder: &str) -> Option<&'static str> {
    match reminder {
        DOCUMENT => Some(
            r##"root ::= "```document\n# " [^\n`]+ "\n" text "\n```"
text ::= ([^`] | "`" [^`] | "``" [^`])+"##,
        ),
        TABLE => Some(
            r##"root ::= "```csv\n" row row{1,200} "```"
row ::= [^#`\n] [^`\n]* "\n""##,
        ),
        _ => None,
    }
}
const CHANGED: &str = "\n\n(If this asks for a change to the file, write the whole changed file again in the same kind of code block.)";

/// Models forget instructions that are far away, small ones most of all. When someone wants a
/// file, this goes right after their message.
pub fn reminder(messages: &[Message]) -> Option<&'static str> {
    let (last, earlier) = messages.split_last()?;
    let text = without_typos(last.content.trim());
    let text = text.as_str();
    if text.len() <= 300 && !HOW.is_match(text) {
        if let Some(found) = DESTINATION.captures(text) {
            return Some(if found.get(1).is_some() {
                TABLE
            } else {
                DOCUMENT
            });
        }
    }
    if QUESTION.is_match(text) || text.len() > 2000 {
        return None;
    }
    if let Some(found) = MAKE.captures(text) {
        let middle = &found[1];
        if INTO.is_match(middle) || !ABOUT.is_match(middle) {
            return Some(if found.get(2).is_some() {
                TABLE
            } else {
                DOCUMENT
            });
        }
    }
    let previous = &earlier.last()?.content;
    let made_file = previous.contains("```document") || previous.contains("```csv");
    (made_file && CHANGE.is_match(text)).then_some(CHANGED)
}

// ---------- Making files ----------

#[derive(Deserialize, Clone, Debug)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Cell {
    Text {
        value: String,
    },
    Number {
        value: f64,
        format: Option<String>,
    },
    /// Only formulas the window could work out itself, so nothing unexpected runs in Excel.
    Formula {
        formula: String,
        value: f64,
        format: Option<String>,
    },
}

pub fn workbook(rows: &[Vec<Cell>]) -> Result<Vec<u8>, String> {
    use rust_xlsxwriter::{Format, Formula, Workbook};
    let failed = |e: rust_xlsxwriter::XlsxError| format!("Couldn't make the Excel file: {e}");
    let mut book = Workbook::new();
    let sheet = book.add_worksheet();
    for (r, row) in rows.iter().enumerate() {
        for (c, cell) in row.iter().enumerate() {
            let at = (
                r as u32,
                u16::try_from(c).map_err(|_| "This table is too wide for Excel.")?,
            );
            let style = |format: &Option<String>| {
                let mut style = Format::new();
                if let Some(format) = format {
                    style = style.set_num_format(format);
                }
                if r == 0 {
                    style = style.set_bold();
                }
                style
            };
            match cell {
                Cell::Text { value: text } => {
                    // Excel allows 32,767 characters in a cell.
                    let text: String = text.chars().take(32_000).collect();
                    sheet.write_string_with_format(at.0, at.1, text, &style(&None))
                }
                Cell::Number { value, format } => {
                    sheet.write_number_with_format(at.0, at.1, *value, &style(format))
                }
                Cell::Formula {
                    formula,
                    value,
                    format,
                } => sheet.write_formula_with_format(
                    at.0,
                    at.1,
                    Formula::new(formula).set_result(value.to_string()),
                    &style(format),
                ),
            }
            .map_err(failed)?;
        }
    }
    if rows.len() > 1 {
        sheet.set_freeze_panes(1, 0).map_err(failed)?;
    }
    for column in 0..rows.iter().map(Vec::len).max().unwrap_or(0) {
        let width = rows
            .iter()
            .filter_map(|row| row.get(column))
            .map(|cell| match cell {
                Cell::Text { value } => value.chars().count(),
                Cell::Number { value, format } | Cell::Formula { value, format, .. } => {
                    // Room for dates, currency signs and separators.
                    let shape = format.as_ref().map_or(0, |f| f.len().min(12));
                    format!("{value:.0}").len() + shape
                }
            });
        let width = width.max().unwrap_or(0).clamp(8, 50) + 2;
        sheet
            .set_column_width(column as u16, width as f64)
            .map_err(failed)?;
    }
    book.save_to_buffer().map_err(failed)
}

/// Prints a page to PDF in a window nobody sees.
#[cfg(windows)]
pub async fn pdf(app: &tauri::AppHandle, address: &str, letter: bool) -> Result<Vec<u8>, String> {
    use std::sync::{Arc, Mutex};
    use tauri::webview::PageLoadEvent;
    use tauri::{WebviewUrl, WebviewWindowBuilder};

    const FAILED: &str = "Couldn't make the PDF. Try saving it as Word instead.";
    let (loaded, ready) = tokio::sync::oneshot::channel::<()>();
    let loaded = Mutex::new(Some(loaded));
    let number = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let window = WebviewWindowBuilder::new(
        app,
        format!("print-{number}"),
        WebviewUrl::External(address.parse().map_err(|_| FAILED)?),
    )
    .visible(false)
    .focused(false)
    .skip_taskbar(true)
    .on_page_load(move |_, page| {
        if page.event() == PageLoadEvent::Finished {
            if let Some(loaded) = loaded.lock().unwrap().take() {
                let _ = loaded.send(());
            }
        }
    })
    .build()
    .map_err(|_| FAILED)?;

    let path = std::env::temp_dir().join(format!("runbn-{number}.pdf"));
    let limit = std::time::Duration::from_secs(60);
    let result = async {
        tokio::time::timeout(limit, ready).await.ok()?.ok()?;
        let (done, printed) = tokio::sync::oneshot::channel::<bool>();
        let done = Arc::new(Mutex::new(Some(done)));
        let target = windows_core::HSTRING::from(path.as_os_str());
        window
            .with_webview(move |webview| {
                let report = done.clone();
                if unsafe { print(&webview, &target, letter, report) }.is_err() {
                    if let Some(done) = done.lock().unwrap().take() {
                        let _ = done.send(false);
                    }
                }
            })
            .ok()?;
        tokio::time::timeout(limit, printed)
            .await
            .ok()?
            .ok()?
            .then_some(())?;
        std::fs::read(&path).ok()
    }
    .await;
    let _ = window.destroy();
    let _ = std::fs::remove_file(&path);
    result.ok_or_else(|| FAILED.into())
}

#[cfg(windows)]
type Report = std::sync::Arc<std::sync::Mutex<Option<tokio::sync::oneshot::Sender<bool>>>>;

#[cfg(windows)]
unsafe fn print(
    webview: &tauri::webview::PlatformWebview,
    target: &windows_core::HSTRING,
    letter: bool,
    report: Report,
) -> windows_core::Result<()> {
    use webview2_com::Microsoft::Web::WebView2::Win32::*;
    use windows_core::Interface;
    let settings = webview
        .environment()
        .cast::<ICoreWebView2Environment6>()?
        .CreatePrintSettings()?;
    let (width, height) = if letter { (8.5, 11.0) } else { (8.27, 11.69) };
    settings.SetPageWidth(width)?;
    settings.SetPageHeight(height)?;
    settings.SetMarginTop(0.9)?;
    settings.SetMarginBottom(0.9)?;
    settings.SetMarginLeft(0.95)?;
    settings.SetMarginRight(0.95)?;
    settings.SetShouldPrintBackgrounds(true)?;
    let finished = webview2_com::PrintToPdfCompletedHandler::create(Box::new(move |error, ok| {
        if let Some(done) = report.lock().unwrap().take() {
            let _ = done.send(error.is_ok() && ok);
        }
        Ok(())
    }));
    webview
        .controller()
        .CoreWebView2()?
        .cast::<ICoreWebView2_7>()?
        .PrintToPdf(target, &settings, &finished)
}

#[cfg(not(windows))]
pub async fn pdf(_: &tauri::AppHandle, _: &str, _: bool) -> Result<Vec<u8>, String> {
    Err("Saving as PDF only works on Windows so far. Save it as Word instead.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_for_files_are_recognised() {
        let kind = |text: &str| reminder(&[Message::new("user", text)]);
        for text in [
            "Write a short letter to my landlord asking to fix the heating, as a Word document",
            "make me a pdf about volcanoes",
            "Turn this into a Word file",
            "Can you create a one-page CV for a chef?",
            "write an essay on the French Revolution",
            "Save that as a PDF",
        ] {
            assert_eq!(kind(text), Some(DOCUMENT), "{text}");
        }
        for text in [
            "Make a monthly budget spreadsheet",
            "I need an excel file to track my workouts",
            "put this in a csv",
        ] {
            assert_eq!(kind(text), Some(TABLE), "{text}");
        }
        for text in [
            "Write a friendly email asking to move a meeting to Friday",
            "Write an email about this report",
            "How do I make a PDF?",
            "Summarise this document",
            "Make a list of the risks in this contract",
            "Explain how a rainbow forms",
        ] {
            assert_eq!(kind(text), None, "{text}");
        }
        let earlier = Message::new("assistant", "```document\n# Letter\n```");
        let chat = |text: &str| [earlier.clone(), Message::new("user", text)];
        assert_eq!(reminder(&chat("Make it shorter")), Some(CHANGED));
        assert_eq!(reminder(&chat("Thank you!")), None);
    }

    #[test]
    fn asking_for_the_last_answer_as_a_file_copies_it() {
        let answer = "## Quantization\n\n```sh\nllama-quantize\n```\nMakes models smaller.";
        let chat = |text: &str| {
            [
                Message::new("user", "what is quantization"),
                Message::new("assistant", answer),
                Message::new("user", text),
            ]
        };
        for text in [
            "generte it in a pdf file and send it to me",
            "generate it in a pdf file and send it to me",
            "convert this to pdf",
            "give me that in pdf",
            "give me the pdf",
            "send it as a pdf",
            "PDF please",
            "can i get this as a pdf?",
            "Download this as pfd",
            "make it a pdf",
        ] {
            let (format, made) = ready_made(&chat(text)).expect(text);
            assert_eq!(format, Format::Pdf, "{text}");
            assert!(made.starts_with("````````document\n## Q"), "{text}");
            assert!(made.contains(answer), "{text}");
        }
        assert_eq!(
            ready_made(&chat("save it as a word file")).unwrap().0,
            Format::Word
        );
        for text in [
            "make me a pdf about volcanoes",
            "make it shorter, as a pdf",
            "translate this to French as a pdf",
            "how do I make a pdf?",
            "don't make a pdf",
            "is this a pdf?",
            "thank you",
            "convert this to excel",
        ] {
            assert_eq!(ready_made(&chat(text)), None, "{text}");
        }
        assert_eq!(ready_made(&[Message::new("user", "make a pdf")]), None);
    }

    #[test]
    fn a_refusal_is_not_mistaken_for_the_answer() {
        let chat = [
            Message::new("user", "what is quantization"),
            Message::new("assistant", "It makes models smaller."),
            Message::new("user", "generte it in a pdf file"),
            Message::new("assistant", "I can't create PDF files."),
            Message::new("user", "generate it in a pdf"),
        ];
        assert!(ready_made(&chat).unwrap().1.contains("smaller"));
    }

    #[test]
    fn files_asked_for_by_name_are_saved() {
        let format = |text: &str| wanted(&[Message::new("user", text)]);
        assert_eq!(format("generte a pdf about volcanoes"), Some(Format::Pdf));
        assert_eq!(
            format("Explain volcanoes to a child as a pdf"),
            Some(Format::Pdf)
        );
        assert_eq!(
            format("Summarise the French Revolution in pdf"),
            Some(Format::Pdf)
        );
        assert_eq!(
            format("list the planets and convert to excel"),
            Some(Format::Excel)
        );
        for text in [
            "Write a letter to my landlord",
            "Summarise this pdf",
            "How do I convert word to pdf?",
            "Explain how to convert a file to pdf",
            "what does it say in the pdf",
            "Translate my general report",
            "Solve this in word problems",
        ] {
            assert_eq!(format(text), None, "{text}");
        }
        let mut earlier = Message::new("assistant", "```document\n# Letter\n```");
        earlier.saved = Some("Letter.pdf".into());
        assert_eq!(
            wanted(&[earlier, Message::new("user", "Make it shorter")]),
            Some(Format::Pdf)
        );
    }

    #[test]
    fn cells_arrive_from_the_window() {
        let rows: Vec<Vec<Cell>> = serde_json::from_str(
            r#"[[{"type":"text","value":"Cost"}],[{"type":"number","value":2.5,"format":"0.00"}],
            [{"type":"formula","formula":"=SUM(A2:A2)","value":2.5}]]"#,
        )
        .unwrap();
        let bytes = workbook(&rows).unwrap();
        let read = crate::files::read("a.xlsx", &bytes).unwrap();
        assert_eq!(read.text, "[Sheet Sheet1]\nCost\n2.5\n2.5");
    }
}
