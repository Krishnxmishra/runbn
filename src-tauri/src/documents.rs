//! Turns what a model wrote into files other programs open: Excel workbooks and PDFs.
//! Word files are put together by the window (see src/lib/word.ts).

use crate::images::CHANGE;
use crate::store::Message;
use regex::Regex;
use serde::Deserialize;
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
    let text = last.content.trim();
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
