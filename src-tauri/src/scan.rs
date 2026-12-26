//! Reads text out of photos and scanned pages with the text recognition built into Windows.
//! It works offline, in the languages installed in Windows.

#[cfg(windows)]
mod recognition {
    use windows::core::{Interface, Result};
    use windows::Data::Pdf::{PdfDocument, PdfPageRenderOptions};
    use windows::Graphics::Imaging::{
        BitmapAlphaMode, BitmapDecoder, BitmapInterpolationMode, BitmapPixelFormat,
        BitmapTransform, ColorManagementMode, ExifOrientationMode,
    };
    use windows::Media::Ocr::OcrEngine;
    use windows::Storage::Streams::{
        DataWriter, IOutputStream, IRandomAccessStream, InMemoryRandomAccessStream,
    };

    pub fn available() -> bool {
        OcrEngine::TryCreateFromUserProfileLanguages().is_ok()
    }

    fn stream(bytes: &[u8]) -> Result<IRandomAccessStream> {
        let stream = InMemoryRandomAccessStream::new()?;
        let writer = DataWriter::CreateDataWriter(&stream.cast::<IOutputStream>()?)?;
        writer.WriteBytes(bytes)?;
        writer.StoreAsync()?.get()?;
        writer.FlushAsync()?.get()?;
        writer.DetachStream()?;
        stream.Seek(0)?;
        stream.cast()
    }

    pub fn picture(bytes: &[u8]) -> Result<String> {
        recognise(&stream(bytes)?)
    }

    fn recognise(stream: &IRandomAccessStream) -> Result<String> {
        let decoder = BitmapDecoder::CreateAsync(stream)?.get()?;
        let (width, height) = (decoder.PixelWidth()?, decoder.PixelHeight()?);
        let longest = width.max(height).max(1) as f64;
        // Small print is recognised better when enlarged, and there is an upper limit.
        let limit = OcrEngine::MaxImageDimension()? as f64;
        let scale = (1600.0 / longest).clamp(1.0, 3.0).min(limit / longest);
        let transform = BitmapTransform::new()?;
        transform.SetScaledWidth((width as f64 * scale) as u32)?;
        transform.SetScaledHeight((height as f64 * scale) as u32)?;
        transform.SetInterpolationMode(BitmapInterpolationMode::Fant)?;
        let bitmap = decoder
            .GetSoftwareBitmapTransformedAsync(
                BitmapPixelFormat::Bgra8,
                BitmapAlphaMode::Premultiplied,
                &transform,
                // Phones store photos sideways with a note on how to turn them.
                ExifOrientationMode::RespectExifOrientation,
                ColorManagementMode::DoNotColorManage,
            )?
            .get()?;
        let engine = OcrEngine::TryCreateFromUserProfileLanguages()?;
        let mut text = String::new();
        for line in engine.RecognizeAsync(&bitmap)?.get()?.Lines()? {
            text.push_str(&line.Text()?.to_string_lossy());
            text.push('\n');
        }
        Ok(text)
    }

    /// Reads these pages of a PDF, counted from 1.
    pub fn pages(bytes: &[u8], pages: &[u32], done: impl Fn(usize)) -> Result<Vec<String>> {
        let document = PdfDocument::LoadFromStreamAsync(&stream(bytes)?)?.get()?;
        let mut texts = Vec::new();
        for (i, number) in pages.iter().enumerate() {
            let page = document.GetPage(number.saturating_sub(1))?;
            let size = page.Size()?;
            let options = PdfPageRenderOptions::new()?;
            // About 250 dots per inch.
            options.SetDestinationWidth((size.Width * 2.6).clamp(400.0, 4000.0) as u32)?;
            let picture = InMemoryRandomAccessStream::new()?;
            page.RenderWithOptionsToStreamAsync(&picture, &options)?
                .get()?;
            texts.push(recognise(&picture.cast()?)?);
            done(i + 1);
        }
        Ok(texts)
    }
}

#[cfg(not(windows))]
mod recognition {
    pub fn available() -> bool {
        false
    }
    pub fn picture(_: &[u8]) -> Result<String, ()> {
        Err(())
    }
    pub fn pages(_: &[u8], _: &[u32], _: impl Fn(usize)) -> Result<Vec<String>, ()> {
        Err(())
    }
}

const MISSING: &str =
    "needs text recognition, which isn't set up in Windows. Add a language with “optical character recognition” in Settings.";

/// The text in a photo or screenshot. Errors continue a sentence that starts with the file name.
pub fn picture(bytes: &[u8]) -> Result<String, String> {
    if !recognition::available() {
        return Err(MISSING.into());
    }
    let text = recognition::picture(bytes).map_err(|_| "couldn't be opened as a picture.")?;
    if text.trim().is_empty() {
        return Err("has no readable text. Models in runbn can read text in pictures, but can't see what else is in them.".into());
    }
    Ok(format!(
        "[This is a picture. Only the text in it could be read:]\n{text}"
    ))
}

pub fn pages(bytes: &[u8], pages: &[u32], done: impl Fn(usize)) -> Result<Vec<String>, String> {
    if !recognition::available() {
        return Err(MISSING.into());
    }
    recognition::pages(bytes, pages, done).map_err(|_| "couldn't be read.".into())
}
