use crate::common::{now_epoch_ms, PlatformError, PlatformResult, RgbaFrame};
use crate::PlatformPermissions;
use pinshot_core::types::{OcrResultData, OcrTextBlock, RectArea};
use std::time::Instant;
use windows::{
    Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap},
    Media::Ocr::OcrEngine,
    Storage::Streams::DataWriter,
};

pub fn check_permissions() -> PlatformPermissions {
    PlatformPermissions {
        screen_capture_granted: true,
        accessibility_granted: true,
        native_ocr_available: OcrEngine::TryCreateFromUserProfileLanguages().is_ok(),
        platform_name: "windows".to_string(),
    }
}

pub fn request_screen_capture_permission() -> bool {
    true
}

/// Runs 0-MB native offline Windows OCR (`Windows.Media.Ocr.OcrEngine`) directly from RGBA pixels.
pub fn recognize_rgba_offline(frame: &RgbaFrame, source_frame_id: &str) -> PlatformResult<OcrResultData> {
    let started = Instant::now();
    if frame.width == 0 || frame.height == 0 {
        return Err(PlatformError::Ocr("empty RGBA frame for Windows OCR".to_string()));
    }

    // Convert RGBA8 -> BGRA8 expected by WinRT SoftwareBitmap::Bgra8
    let mut bgra = vec![0u8; frame.rgba.len()];
    for (src, dst) in frame
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .zip(bgra.as_chunks_mut::<4>().0.iter_mut())
    {
        dst[0] = src[2];
        dst[1] = src[1];
        dst[2] = src[0];
        dst[3] = src[3];
    }

    let writer = DataWriter::new()
        .map_err(|e| PlatformError::Ocr(format!("DataWriter::new failed: {e}")))?;
    writer
        .WriteBytes(&bgra)
        .map_err(|e| PlatformError::Ocr(format!("DataWriter::WriteBytes failed: {e}")))?;
    let buffer = writer
        .DetachBuffer()
        .map_err(|e| PlatformError::Ocr(format!("DataWriter::DetachBuffer failed: {e}")))?;

    let bitmap = SoftwareBitmap::CreateCopyFromBuffer(
        &buffer,
        BitmapPixelFormat::Bgra8,
        frame.width as i32,
        frame.height as i32,
    )
    .map_err(|e| PlatformError::Ocr(format!("SoftwareBitmap creation failed: {e}")))?;

    let engine = create_windows_ocr_engine()?;
    let ocr_op = engine
        .RecognizeAsync(&bitmap)
        .map_err(|e| PlatformError::Ocr(format!("RecognizeAsync failed: {e}")))?;
    let ocr_res = ocr_op
        .get()
        .map_err(|e| PlatformError::Ocr(format!("RecognizeAsync::get failed: {e}")))?;

    let mut blocks = Vec::new();
    let mut line_texts = Vec::new();

    if let Ok(lines) = ocr_res.Lines() {
        for (idx, line) in lines.into_iter().enumerate() {
            let text = line.Text().map(|h| h.to_string()).unwrap_or_default();
            if text.trim().is_empty() {
                continue;
            }
            let bounds = compute_line_bounds(&line, frame.width, frame.height);
            line_texts.push(text.clone());
            blocks.push(OcrTextBlock {
                id: format!("win_ocr_{idx}"),
                text,
                bounds,
                confidence: 0.96,
            });
        }
    }

    let full_text = if line_texts.is_empty() {
        ocr_res.Text().map(|h| h.to_string()).unwrap_or_default()
    } else {
        line_texts.join("\n")
    };
    let char_count = full_text.chars().filter(|c| !c.is_whitespace()).count();
    let line_count = blocks.len();

    Ok(OcrResultData {
        result_id: format!("ocr_{}", uuid::Uuid::new_v4().simple()),
        source_frame_id: source_frame_id.to_string(),
        source_width: frame.width,
        source_height: frame.height,
        full_text,
        blocks,
        char_count,
        line_count,
        elapsed_ms: started.elapsed().as_millis() as u64,
        engine_name: "Windows.Media.Ocr (Native 0-MB)".to_string(),
        created_at: now_epoch_ms(),
    })
}

fn create_windows_ocr_engine() -> PlatformResult<OcrEngine> {
    if let Ok(engine) = OcrEngine::TryCreateFromUserProfileLanguages() {
        return Ok(engine);
    }
    if let Ok(langs) = OcrEngine::AvailableRecognizerLanguages() {
        for lang in langs {
            if let Ok(engine) = OcrEngine::TryCreateFromLanguage(&lang) {
                return Ok(engine);
            }
        }
    }
    Err(PlatformError::Ocr(
        "未检测到可用的 Windows 系统 OCR 语言包，请在系统设置中安装中文或英文语言包".to_string(),
    ))
}

fn compute_line_bounds(
    line: &windows::Media::Ocr::OcrLine,
    img_w: u32,
    img_h: u32,
) -> RectArea {
    let mut min_x = f32::MAX;
    let mut min_y = f32::MAX;
    let mut max_x = 0.0_f32;
    let mut max_y = 0.0_f32;
    let mut any = false;

    if let Ok(words) = line.Words() {
        for word in words {
            if let Ok(r) = word.BoundingRect() {
                any = true;
                min_x = min_x.min(r.X);
                min_y = min_y.min(r.Y);
                max_x = max_x.max(r.X + r.Width);
                max_y = max_y.max(r.Y + r.Height);
            }
        }
    }

    if !any {
        return RectArea {
            x: 0,
            y: 0,
            width: img_w.max(1),
            height: 20.min(img_h.max(1)),
        };
    }

    let x = min_x.max(0.0).round() as i32;
    let y = min_y.max(0.0).round() as i32;
    let width = ((max_x - min_x).round().max(1.0) as u32).min(img_w.max(1));
    let height = ((max_y - min_y).round().max(1.0) as u32).min(img_h.max(1));
    RectArea {
        x,
        y,
        width,
        height,
    }
}
