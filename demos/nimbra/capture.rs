use dioxus::desktop::wry::WebViewExtMacOS;
use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep, NSImage, NSWindowButton};
use objc2_foundation::{NSDictionary, NSError};
use std::path::Path;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

pub async fn compare(reference: std::path::PathBuf) {
    if let Err(error) = document_ready().await {
        eprintln!("Inbox layout check failed: {error}");
        std::process::exit(1);
    }
    let callback = block2::RcBlock::new(move |snapshot: *mut NSImage, error: *mut NSError| {
        // WebKit retains both callback arguments for the duration of this call.
        let result = match unsafe { (snapshot.as_ref(), error.as_ref()) } {
            (_, Some(error)) => Err(error.to_string().into()),
            (Some(snapshot), None) => measure(snapshot, &reference),
            _ => Err("WebKit returned no snapshot".into()),
        };
        if let Err(error) = result {
            eprintln!("Comparison failed: {error}");
            std::process::exit(1);
        }
        std::process::exit(0);
    });
    let view = dioxus::desktop::window().webview.webview();
    // Dioxus runs this future on the main thread. WebKit copies the completion block.
    unsafe { view.takeSnapshotWithConfiguration_completionHandler(None, &callback) }
}

async fn document_ready() -> Result<()> {
    let centers = dioxus::prelude::document::eval(
        r#"
        await document.fonts.ready;
        await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
        return Array.from(document.querySelectorAll('header > svg, header button'), element => {
            const rect = element.getBoundingClientRect();
            return rect.y + rect.height / 2;
        });
    "#,
    )
    .join::<Vec<f64>>()
    .await?;
    if centers.is_empty() {
        return Err("no header controls found".into());
    }
    let desktop = dioxus::desktop::window();
    let window = desktop.webview.ns_window();
    let webview = desktop.webview.webview();
    for kind in [
        NSWindowButton::CloseButton,
        NSWindowButton::MiniaturizeButton,
        NSWindowButton::ZoomButton,
    ] {
        let button = window
            .standardWindowButton(kind)
            .ok_or("missing native window button")?;
        let rect = button.convertRect_toView(button.bounds(), Some(&webview));
        let native_center = rect.origin.y + rect.size.height / 2.;
        for &center in &centers {
            if (center - native_center).abs() > 0.5 {
                return Err(format!(
                    "header center {center} differs from macOS button center {native_center}"
                )
                .into());
            }
        }
    }
    Ok(())
}

fn measure(snapshot: &NSImage, reference: &Path) -> Result<()> {
    let data = snapshot.TIFFRepresentation().ok_or("missing image data")?;
    let bitmap = NSBitmapImageRep::imageRepWithData(&data).ok_or("invalid bitmap")?;
    // Empty properties request the default lossless PNG representation.
    let png = unsafe {
        bitmap.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new())
    }
    .ok_or("PNG encoding failed")?;
    let expected = image::open(reference)?.to_rgb8();
    let output = Path::new(".cache/nimbra");
    std::fs::create_dir_all(output)?;
    let bytes = png.to_vec();
    std::fs::write(output.join("actual.png"), &bytes)?;
    let actual = image::load_from_memory(&bytes)?.to_rgb8();
    // Keep the native-resolution capture for inspection. Only normalize the
    // comparison buffer for the supplied fixture at the app's initial size.
    let mut actual = if actual.dimensions() == expected.dimensions() {
        actual
    } else if expected.dimensions() == (1984, 1234)
        && [1, 2].into_iter().any(|scale| {
            actual.dimensions()
                == (
                    crate::WINDOW_SIZE.width * scale,
                    crate::WINDOW_SIZE.height * scale,
                )
        })
    {
        image::imageops::resize(
            &actual,
            expected.width(),
            expected.height(),
            image::imageops::FilterType::Triangle,
        )
    } else {
        return Err(format!(
            "capture {:?} differs in size from reference {:?}",
            actual.dimensions(),
            expected.dimensions()
        )
        .into());
    };
    let mut total = 0u64;
    let mut different = 0u64;
    for (pixel, target) in actual.pixels_mut().zip(expected.pixels()) {
        let errors = [0, 1, 2].map(|channel| pixel[channel].abs_diff(target[channel]));
        total += errors.iter().copied().map(u64::from).sum::<u64>();
        different += u64::from(errors.iter().any(|&value| value > 10));
        pixel.0 = errors.map(|value| value.saturating_mul(4));
    }
    actual.save(output.join("diff.png"))?;
    let pixels = f64::from(actual.width()) * f64::from(actual.height());
    println!(
        "RGB mean absolute error {:.4}/255, {:.3}% of pixels differ by >10 in any channel",
        total as f64 / (pixels * 3.),
        100. * different as f64 / pixels
    );
    Ok(())
}
