use std::{error::Error, fmt, path::Path};

use axum::{
    body::{Body, Bytes},
    extract::multipart::Field,
    http::StatusCode,
    response::Response,
};

use crate::utils::response::{to_error_response, to_error_response_with_message};

/// Maximum size of a single uploaded image.
pub const MAX_IMAGE_BYTES: usize = 5 * 1024 * 1024;

/// Request-level cap leaves room for the multipart boundary and non-file fields
/// while still bounding how much an upload request can buffer.
pub const MAX_UPLOAD_REQUEST_BYTES: usize = MAX_IMAGE_BYTES + 1024 * 1024;

const PNG_SIGNATURE: [u8; 8] = [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageKind {
    Jpeg,
    Png,
    WebP,
}

impl ImageKind {
    /// Canonical extension for the detected format. Never reuse the client
    /// supplied extension when naming the stored file.
    pub fn extension(self) -> &'static str {
        match self {
            Self::Jpeg => "jpg",
            Self::Png => "png",
            Self::WebP => "webp",
        }
    }
}

#[derive(Debug)]
pub enum UploadError {
    Empty,
    TooLarge,
    UnsupportedExtension,
    UnsupportedContentType,
    UnsupportedFormat,
    ContentTypeMismatch,
    MissingFilename,
    MalformedMultipart,
    MissingFile,
    Io(std::io::Error),
}

impl UploadError {
    pub fn is_client_error(&self) -> bool {
        !matches!(self, Self::Io(_))
    }
}

impl fmt::Display for UploadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => write!(f, "Image file is empty."),
            Self::TooLarge => write!(f, "Image must be 5 MB or smaller."),
            Self::UnsupportedExtension | Self::UnsupportedFormat => {
                write!(f, "Only JPEG, PNG, and WebP images are allowed.")
            }
            Self::UnsupportedContentType => {
                write!(f, "Unsupported image content type.")
            }
            Self::ContentTypeMismatch => {
                write!(f, "The image content does not match its file type.")
            }
            Self::MissingFilename => write!(f, "Uploaded file must have a filename."),
            Self::MalformedMultipart => write!(f, "Failed to read uploaded file."),
            Self::MissingFile => write!(f, "Image file is required."),
            Self::Io(error) => write!(f, "Failed to store the uploaded image: {error}"),
        }
    }
}

impl Error for UploadError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            _ => None,
        }
    }
}

impl From<std::io::Error> for UploadError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

pub struct UploadedImage {
    pub content: Bytes,
    pub kind: ImageKind,
}

pub fn validate_image(
    file_name: &str,
    declared_content_type: Option<&str>,
    content: &[u8],
) -> Result<ImageKind, UploadError> {
    if content.is_empty() {
        return Err(UploadError::Empty);
    }
    if content.len() > MAX_IMAGE_BYTES {
        return Err(UploadError::TooLarge);
    }

    let extension = Path::new(file_name)
        .extension()
        .and_then(|value| value.to_str())
        .ok_or(UploadError::UnsupportedExtension)?;
    let extension_kind = match extension.to_ascii_lowercase().as_str() {
        "jpg" | "jpeg" => ImageKind::Jpeg,
        "png" => ImageKind::Png,
        "webp" => ImageKind::WebP,
        _ => return Err(UploadError::UnsupportedExtension),
    };

    let detected_kind = detect_image_kind(content).ok_or(UploadError::UnsupportedFormat)?;
    if detected_kind != extension_kind {
        return Err(UploadError::ContentTypeMismatch);
    }

    if let Some(declared) = declared_content_type {
        let declared = declared
            .split(';')
            .next()
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase();
        let declared_kind = match declared.as_str() {
            "" | "application/octet-stream" => None,
            "image/jpeg" | "image/jpg" => Some(ImageKind::Jpeg),
            "image/png" => Some(ImageKind::Png),
            "image/webp" => Some(ImageKind::WebP),
            _ => return Err(UploadError::UnsupportedContentType),
        };
        if let Some(declared_kind) = declared_kind
            && declared_kind != detected_kind
        {
            return Err(UploadError::ContentTypeMismatch);
        }
    }

    Ok(detected_kind)
}

pub async fn read_image_field(field: Field<'_>) -> Result<UploadedImage, UploadError> {
    let file_name = field
        .file_name()
        .ok_or(UploadError::MissingFilename)?
        .to_string();
    let content_type = field.content_type().map(str::to_string);
    let content = field
        .bytes()
        .await
        .map_err(|_| UploadError::MalformedMultipart)?;
    let kind = validate_image(&file_name, content_type.as_deref(), &content)?;
    Ok(UploadedImage { content, kind })
}

pub fn upload_error_response(error: UploadError) -> Response<Body> {
    if error.is_client_error() {
        to_error_response_with_message(&error.to_string(), StatusCode::BAD_REQUEST)
    } else {
        to_error_response(error, StatusCode::INTERNAL_SERVER_ERROR)
    }
}

fn detect_image_kind(content: &[u8]) -> Option<ImageKind> {
    if content.len() >= 3 && content[0..3] == [0xFF, 0xD8, 0xFF] {
        return Some(ImageKind::Jpeg);
    }
    if content.len() >= PNG_SIGNATURE.len() && content[..PNG_SIGNATURE.len()] == PNG_SIGNATURE {
        return Some(ImageKind::Png);
    }
    if content.len() >= 12 && &content[0..4] == b"RIFF" && &content[8..12] == b"WEBP" {
        return Some(ImageKind::WebP);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn jpeg() -> Vec<u8> {
        vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10, 0x4A, 0x46, 0x49, 0x46]
    }

    fn png() -> Vec<u8> {
        let mut bytes = PNG_SIGNATURE.to_vec();
        bytes.extend_from_slice(&[0x00, 0x00, 0x00, 0x0D]);
        bytes
    }

    fn webp() -> Vec<u8> {
        let mut bytes = b"RIFF".to_vec();
        bytes.extend_from_slice(&[0x24, 0x00, 0x00, 0x00]);
        bytes.extend_from_slice(b"WEBP");
        bytes
    }

    #[test]
    fn accepts_supported_formats() {
        assert_eq!(
            validate_image("photo.jpg", Some("image/jpeg"), &jpeg()).unwrap(),
            ImageKind::Jpeg
        );
        assert_eq!(
            validate_image("photo.png", Some("image/png"), &png()).unwrap(),
            ImageKind::Png
        );
        assert_eq!(
            validate_image("photo.webp", Some("image/webp"), &webp()).unwrap(),
            ImageKind::WebP
        );
    }

    #[test]
    fn accepts_missing_and_octet_stream_content_types() {
        assert!(validate_image("photo.jpg", None, &jpeg()).is_ok());
        assert!(validate_image("photo.jpg", Some("application/octet-stream"), &jpeg()).is_ok());
    }

    #[test]
    fn rejects_disguised_html() {
        let html = b"<html><script>alert(1)</script></html>";
        assert!(validate_image("photo.jpg", Some("text/html"), html).is_err());
        assert!(matches!(
            validate_image("photo.jpg", Some("image/jpeg"), html),
            Err(UploadError::UnsupportedFormat)
        ));
    }

    #[test]
    fn rejects_extension_mismatch() {
        assert!(matches!(
            validate_image("photo.png", Some("image/png"), &jpeg()),
            Err(UploadError::ContentTypeMismatch)
        ));
    }

    #[test]
    fn rejects_mime_mismatch() {
        assert!(matches!(
            validate_image("photo.jpg", Some("image/png"), &jpeg()),
            Err(UploadError::ContentTypeMismatch)
        ));
    }

    #[test]
    fn rejects_unsupported_extension_and_mime() {
        assert!(matches!(
            validate_image("photo.svg", Some("image/svg+xml"), &jpeg()),
            Err(UploadError::UnsupportedExtension)
        ));
        assert!(matches!(
            validate_image("photo.jpg", Some("image/svg+xml"), &jpeg()),
            Err(UploadError::UnsupportedContentType)
        ));
    }

    #[test]
    fn rejects_empty_and_oversized_images() {
        assert!(matches!(
            validate_image("photo.jpg", None, &[]),
            Err(UploadError::Empty)
        ));
        let oversized = vec![0xFF; MAX_IMAGE_BYTES + 1];
        assert!(matches!(
            validate_image("photo.jpg", None, &oversized),
            Err(UploadError::TooLarge)
        ));
    }
}
