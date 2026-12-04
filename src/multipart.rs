//! A form as `multipart/form-data` writes it, which ComfyUI and video-desk take pictures in.

/// A form of `fields` and `file` (its field, file name, type and bytes) as
/// `multipart/form-data` writes it between `boundary`s.
#[must_use]
pub fn form(boundary: &str, fields: &[(&str, &str)], file: (&str, &str, &str, &[u8])) -> Vec<u8> {
    let mut body = Vec::new();
    for (name, value) in fields {
        body.extend_from_slice(
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
            )
            .as_bytes(),
        );
    }
    let (field, name, kind, bytes) = file;
    body.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"{field}\"; filename=\"{name}\"\r\n\
             Content-Type: {kind}\r\n\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(bytes);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    body
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_is_uploaded_as_a_form_of_its_fields_and_its_file() {
        let body = form(
            "XyZ",
            &[("type", "input"), ("subfolder", "image-desk")],
            ("image", "ab12.png", "image/png", b"\x89PNG..."),
        );
        let expected = b"--XyZ\r\nContent-Disposition: form-data; name=\"type\"\r\n\r\ninput\r\n\
--XyZ\r\nContent-Disposition: form-data; name=\"subfolder\"\r\n\r\nimage-desk\r\n\
--XyZ\r\nContent-Disposition: form-data; name=\"image\"; filename=\"ab12.png\"\r\n\
Content-Type: image/png\r\n\r\n\x89PNG...\r\n--XyZ--\r\n";
        assert_eq!(
            String::from_utf8_lossy(&body),
            String::from_utf8_lossy(expected)
        );
        assert_eq!(body, expected);
    }
}
