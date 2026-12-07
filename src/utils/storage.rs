use std::{
    error::Error,
    path::{Component, Path, PathBuf},
};

use axum::{
    body::Bytes,
    http::{
        HeaderMap, HeaderValue,
        header::{CONTENT_DISPOSITION, CONTENT_TYPE},
    },
};
use tokio::{
    fs::{self, File},
    io::{AsyncReadExt, AsyncWriteExt},
};
use uuid::Uuid;

use crate::{
    env::ENV,
    utils::uploads::{ImageKind, UploadError, UploadedImage},
};

fn validate_relative_path(relative_path: &str) -> Result<&Path, UploadError> {
    let path = Path::new(relative_path);
    if path.is_absolute()
        || path
            .components()
            .any(|component| !matches!(component, Component::Normal(_)))
    {
        return Err(UploadError::Io(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "invalid upload path",
        )));
    }
    Ok(path)
}

fn upload_path(relative_path: &str) -> Result<PathBuf, UploadError> {
    Ok(ENV.upload_dir.join(validate_relative_path(relative_path)?))
}

fn content_type_for(path: &Path) -> HeaderValue {
    mime_guess::from_path(path)
        .first_or_octet_stream()
        .as_ref()
        .parse()
        .unwrap_or_else(|_| HeaderValue::from_static("application/octet-stream"))
}

fn attachment_header(path: &Path) -> HeaderValue {
    let file_name = path
        .file_name()
        .map(|value| {
            value
                .to_string_lossy()
                .replace(['"', '\\', '\r', '\n'], "_")
        })
        .unwrap_or_default();
    HeaderValue::from_str(&format!("attachment; filename=\"{file_name}\""))
        .unwrap_or_else(|_| HeaderValue::from_static("attachment"))
}

async fn store_file(
    file_content: Bytes,
    kind: ImageKind,
    sub_dir: &str,
    old_image_path: Option<String>,
) -> Result<String, UploadError> {
    let upload_dir = ENV.upload_dir.clone();
    let upload_directory_full_path = upload_dir.join(sub_dir);
    fs::create_dir_all(&upload_directory_full_path).await?;

    let updated_file_name = format!("{}.{}", Uuid::new_v4(), kind.extension());
    let relative_path = format!("{sub_dir}/{updated_file_name}");
    let file_path = upload_dir.join(&relative_path);

    let mut file = File::create(&file_path).await?;
    if let Err(error) = file.write_all(&file_content).await {
        let _ = fs::remove_file(&file_path).await;
        return Err(UploadError::Io(error));
    }
    if let Err(error) = file.flush().await {
        let _ = fs::remove_file(&file_path).await;
        return Err(UploadError::Io(error));
    }
    drop(file);

    // Only remove the previous image after the new one is safely written.
    if let Some(old_relative_path) = old_image_path {
        remove_uploaded_file(&old_relative_path).await;
    }

    Ok(relative_path)
}

pub async fn store_retreat_gallery(
    file: UploadedImage,
    old_image_path: Option<String>,
) -> Result<String, UploadError> {
    store_file(file.content, file.kind, "retreat/gallery", old_image_path).await
}

pub async fn store_image(
    file: UploadedImage,
    sub_dir: &str,
    old_image_path: Option<String>,
) -> Result<String, UploadError> {
    store_file(file.content, file.kind, sub_dir, old_image_path).await
}

async fn remove_uploaded_file(image_path: &str) {
    let full_path = match upload_path(image_path) {
        Ok(path) => path,
        Err(error) => {
            tracing::warn!(path = image_path, error = %error, "Refusing to remove unsafe upload path");
            return;
        }
    };
    if fs::remove_file(&full_path).await.is_err() {
        tracing::warn!(path = %full_path.display(), "Failed to remove upload");
    }
}

pub async fn remove_retreat_gallery(image_path: String) {
    remove_uploaded_file(&image_path).await;
}

pub async fn remove_image(image_path: String) {
    remove_uploaded_file(&image_path).await;
}

pub async fn read_image_with_headers(
    image_path: String,
) -> Result<(Vec<u8>, HeaderMap), Box<dyn Error>> {
    let full_path = upload_path(&image_path)?;
    let mut image_content: Vec<u8> = Vec::new();
    let mut file = File::open(&full_path).await?;
    file.read_to_end(&mut image_content).await?;

    let mut headers = HeaderMap::new();
    headers.insert(CONTENT_TYPE, content_type_for(&full_path));
    headers.insert(CONTENT_DISPOSITION, attachment_header(&full_path));
    Ok((image_content, headers))
}

pub async fn read_retreat_gallery_with_headers(
    image_path: String,
) -> Result<(Vec<u8>, HeaderMap), Box<dyn Error>> {
    let gallery_path = upload_path(&image_path)?;
    let mut image_content: Vec<u8> = Vec::new();

    let mut file = File::open(&gallery_path).await?;
    file.read_to_end(&mut image_content).await?;

    let mut headers = HeaderMap::new();
    headers.insert(CONTENT_TYPE, content_type_for(&gallery_path));
    headers.insert(CONTENT_DISPOSITION, attachment_header(&gallery_path));
    Ok((image_content, headers))
}

#[cfg(test)]
mod tests {
    use super::validate_relative_path;

    #[test]
    fn rejects_absolute_and_parent_paths() {
        assert!(validate_relative_path("/etc/passwd").is_err());
        assert!(validate_relative_path("../secret.png").is_err());
        assert!(validate_relative_path("retreat/../../secret.png").is_err());
    }

    #[test]
    fn accepts_normal_relative_paths() {
        assert!(validate_relative_path("retreat/thumbnail/image.jpg").is_ok());
    }
}
