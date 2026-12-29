use anyhow::{Result, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use nsh_core::prelude::*;
use std::{
    io::Read,
    path::{Path, PathBuf},
    time::Duration,
};

const MAX_IMAGE_BYTES: u64 = 24 * 1024 * 1024;

// Never pass an untrusted Markdown URL directly to a platform image loader.
// Only a project-relative file or a bounded HTTP(S) response can reach it.
fn read(src: &str, project: &Path, folder: &str) -> Result<String> {
    let mut input: Box<dyn Read> = if crate::reader::web_url(src) {
        let response = reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(15))
            .redirect(reqwest::redirect::Policy::limited(5))
            .user_agent(concat!("dusk/", env!("CARGO_PKG_VERSION")))
            .build()?
            .get(src)
            .send()?
            .error_for_status()?;
        ensure!(
            response
                .content_length()
                .is_none_or(|n| n <= MAX_IMAGE_BYTES),
            "Image exceeds 24 MiB"
        );
        Box::new(response)
    } else {
        let relative = crate::reader::relative_path(src)
            .ok_or_else(|| anyhow::anyhow!("Invalid image path"))?;
        let root = project.canonicalize()?;
        let file = root.join(folder).join(relative.as_ref()).canonicalize()?;
        ensure!(
            file.starts_with(root) && file.is_file(),
            "Invalid image path"
        );
        Box::new(std::fs::File::open(file)?)
    };
    let mut bytes = vec![];
    input
        .by_ref()
        .take(MAX_IMAGE_BYTES + 1)
        .read_to_end(&mut bytes)?;
    ensure!(
        bytes.len() <= MAX_IMAGE_BYTES as usize,
        "Image exceeds 24 MiB"
    );
    let kind = if bytes.starts_with(b"\x89PNG") {
        "png"
    } else if bytes.starts_with(b"GIF8") {
        "gif"
    } else if bytes.starts_with(b"RIFF") {
        "webp"
    } else if bytes.starts_with(b"BM") {
        "bmp"
    } else if bytes.starts_with(b"\xff\xd8") {
        "jpeg"
    } else if std::str::from_utf8(&bytes).is_ok_and(|s| {
        s.trim_start().starts_with("<svg") || (s.starts_with("<?xml") && s.contains("<svg"))
    }) {
        "svg+xml"
    } else {
        anyhow::bail!("Unsupported image")
    };
    Ok(format!(
        "data:image/{kind};base64,{}",
        STANDARD.encode(bytes)
    ))
}

pub fn render(src: String, alt: String, project: PathBuf, folder: String) -> impl IntoElement {
    let muted = crate::style::colors().muted;
    let loaded = signal(None);
    spawn(async move {
        let Ok(uri) = smol::unblock(move || read(&src, &project, &folder)).await else {
            return;
        };
        if let Ok(size) = image_size(uri.clone()).await {
            loaded.set(Some((uri, size)));
        }
    });
    dynamic(move || {
        loaded.with(|value| match value {
            Some((uri, size)) => image(uri.clone())
                .w(px(size.width.0 as f32))
                .max_w(relative(1.))
                .aspect_ratio(size.width.0 as f32 / (size.height.0 as f32).max(1.))
                .rounded(px(8.))
                .label(alt.clone())
                .into_element(),
            None => crate::style::label(alt.clone(), 14., muted).into_element(),
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn project_images_stay_inside_the_project() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let project = dir.path().join("Notes");
        std::fs::create_dir(&project)?;
        std::fs::write(project.join("a b.png"), b"\x89PNG")?;
        std::fs::write(dir.path().join("outside.png"), b"\x89PNG")?;
        assert!(read("a%20b.png", &project, "")?.starts_with("data:image/png;base64,"));
        std::fs::create_dir(project.join("Travel"))?;
        std::fs::write(project.join("Travel/map.png"), b"\x89PNG")?;
        assert!(read("map.png", &project, "Travel").is_ok());
        assert!(read("../a%20b.png", &project, "Travel").is_ok());
        assert!(read("../../outside.png", &project, "Travel").is_err());
        for path in [
            "../outside.png",
            "%2e%2e/outside.png",
            "/outside.png",
            "file:///outside.png",
        ] {
            assert!(read(path, &project, "").is_err());
        }
        Ok(())
    }
}
