use std::{
    io,
    ptr::{null, null_mut},
};
use windows_sys::Win32::{Foundation::LocalFree, Security::Cryptography::*};

pub fn protect(text: &str) -> io::Result<Vec<u8>> {
    transform(text.as_bytes(), true)
}

pub fn reveal(blob: &[u8]) -> io::Result<String> {
    String::from_utf8(transform(blob, false)?).map_err(io::Error::other)
}

fn transform(bytes: &[u8], encrypt: bool) -> io::Result<Vec<u8>> {
    let input = CRYPT_INTEGER_BLOB {
        cbData: bytes.len().try_into().map_err(io::Error::other)?,
        pbData: bytes.as_ptr().cast_mut(),
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    unsafe {
        let success = if encrypt {
            CryptProtectData(
                &input,
                null(),
                null(),
                null_mut(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        } else {
            CryptUnprotectData(
                &input,
                null_mut(),
                null(),
                null_mut(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        if success == 0 {
            return Err(io::Error::last_os_error());
        }
        let result = if output.cbData == 0 {
            Vec::new()
        } else {
            std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec()
        };
        if !encrypt {
            for index in 0..output.cbData as usize {
                output.pbData.add(index).write_volatile(0);
            }
        }
        LocalFree(output.pbData.cast());
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::{GroupFilter, Kind, Library};

    #[test]
    fn private_inbox_capture_survives_restart_as_ciphertext() {
        let root = std::env::temp_dir().join(format!(
            "still-private-{}-{}",
            std::process::id(),
            crate::store::now()
        ));
        let secret = "private example فارسی 🌱";
        let mut library = Library::load(root.clone()).unwrap();
        let entry = library.create(Kind::Note);
        entry.title = "Private capture".into();
        entry.inbox = true;
        entry.private = Some(protect(secret).unwrap());
        library.save().unwrap();
        assert!(
            !std::fs::read_to_string(root.join("library.json"))
                .unwrap()
                .contains(secret)
        );
        let restored = Library::load(root.clone()).unwrap();
        let entry = restored.current().unwrap();
        assert!(entry.body.is_empty() && GroupFilter::Inbox.matches(entry));
        assert_eq!(reveal(entry.private.as_deref().unwrap()).unwrap(), secret);
        std::fs::remove_file(root.join("library.json")).unwrap();
        std::fs::remove_dir(root).unwrap();
    }
}
