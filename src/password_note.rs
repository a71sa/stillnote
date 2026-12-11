use std::{io, mem::size_of, ptr::null_mut};
use windows_sys::Win32::Security::Cryptography::*;
use zeroize::Zeroizing;

const MAGIC: &[u8] = b"STILL-PASSWORD";
const VERSION: u8 = 1;
const ITERATIONS: u64 = 600_000;
const SALT: usize = 16;
const NONCE: usize = 12;
const TAG: usize = 16;
const HEADER: usize = MAGIC.len() + 1 + SALT + NONCE + TAG;

pub fn is_password_note(blob: &[u8]) -> bool {
    blob.starts_with(MAGIC)
}

pub struct Session {
    salt: [u8; SALT],
    key: Zeroizing<[u8; 32]>,
}

impl Session {
    pub fn new(password: &str) -> io::Result<Self> {
        Self::derive(password, random()?)
    }

    fn derive(password: &str, salt: [u8; SALT]) -> io::Result<Self> {
        let mut key = Zeroizing::new([0; 32]);
        let len = u32::try_from(password.len()).map_err(io::Error::other)?;
        status(unsafe {
            BCryptDeriveKeyPBKDF2(
                BCRYPT_HMAC_SHA256_ALG_HANDLE,
                password.as_ptr(),
                len,
                salt.as_ptr(),
                SALT as u32,
                ITERATIONS,
                key.as_mut_ptr(),
                32,
                0,
            )
        })?;
        Ok(Self { salt, key })
    }

    pub fn unlock(password: &str, blob: &[u8]) -> io::Result<(Self, Zeroizing<String>)> {
        if !is_password_note(blob) || blob.len() < HEADER || blob[MAGIC.len()] != VERSION {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Unsupported password note format.",
            ));
        }
        let header = MAGIC.len() + 1;
        let salt = blob[header..header + SALT].try_into().unwrap();
        let mut nonce = blob[header + SALT..header + SALT + NONCE]
            .try_into()
            .unwrap();
        let mut tag = blob[header + SALT + NONCE..HEADER].try_into().unwrap();
        let session = Self::derive(password, salt)?;
        let bytes = session
            .transform(&blob[HEADER..], &mut nonce, &mut tag, false)
            .map_err(|_| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    "The password is incorrect or the note is damaged.",
                )
            })?;
        let text = std::str::from_utf8(&bytes)
            .map_err(io::Error::other)?
            .to_owned();
        Ok((session, Zeroizing::new(text)))
    }

    pub fn seal(&self, text: &str) -> io::Result<Vec<u8>> {
        let mut nonce = random()?;
        let mut tag = [0; TAG];
        let ciphertext = self.transform(text.as_bytes(), &mut nonce, &mut tag, true)?;
        let mut blob = Vec::with_capacity(HEADER + ciphertext.len());
        blob.extend_from_slice(MAGIC);
        blob.push(VERSION);
        blob.extend_from_slice(&self.salt);
        blob.extend_from_slice(&nonce);
        blob.extend_from_slice(&tag);
        blob.extend_from_slice(&ciphertext);
        Ok(blob)
    }

    fn transform(
        &self,
        input: &[u8],
        nonce: &mut [u8; NONCE],
        tag: &mut [u8; TAG],
        encrypt: bool,
    ) -> io::Result<Zeroizing<Vec<u8>>> {
        let len = u32::try_from(input.len()).map_err(io::Error::other)?;
        let mut key = Key(null_mut());
        status(unsafe {
            BCryptGenerateSymmetricKey(
                BCRYPT_AES_GCM_ALG_HANDLE,
                &mut key.0,
                null_mut(),
                0,
                self.key.as_ptr(),
                32,
                0,
            )
        })?;
        let info = BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO {
            cbSize: size_of::<BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO>() as u32,
            dwInfoVersion: BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO_VERSION,
            pbNonce: nonce.as_mut_ptr(),
            cbNonce: NONCE as u32,
            pbTag: tag.as_mut_ptr(),
            cbTag: TAG as u32,
            ..Default::default()
        };
        let mut output = Zeroizing::new(vec![0; input.len().max(1)]);
        let mut written = 0;
        let transform = if encrypt {
            BCryptEncrypt
        } else {
            BCryptDecrypt
        };
        status(unsafe {
            transform(
                key.0,
                input.as_ptr(),
                len,
                (&info as *const BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO).cast(),
                null_mut(),
                0,
                output.as_mut_ptr(),
                len,
                &mut written,
                0,
            )
        })?;
        output.truncate(written as usize);
        Ok(output)
    }
}

struct Key(BCRYPT_KEY_HANDLE);

impl Drop for Key {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { BCryptDestroyKey(self.0) };
        }
    }
}

fn random<const N: usize>() -> io::Result<[u8; N]> {
    let mut bytes = [0; N];
    status(unsafe {
        BCryptGenRandom(
            null_mut(),
            bytes.as_mut_ptr(),
            N as u32,
            BCRYPT_USE_SYSTEM_PREFERRED_RNG,
        )
    })?;
    Ok(bytes)
}

fn status(value: i32) -> io::Result<()> {
    if value >= 0 {
        Ok(())
    } else {
        Err(io::Error::other(format!(
            "Windows cryptography returned 0x{:08X}.",
            value as u32
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::{Kind, Library};

    #[test]
    fn saved_password_note_authenticates_and_keeps_body_out_of_search() {
        let password = "example passphrase ۴۲";
        let body = "unique confidential text\nفارسی 🌱";
        let session = Session::new(password).unwrap();
        let blob = session.seal(body).unwrap();
        assert_ne!(blob, session.seal(body).unwrap());
        assert!(Session::unlock("wrong password", &blob).is_err());
        let mut corrupt = blob.clone();
        *corrupt.last_mut().unwrap() ^= 1;
        assert!(Session::unlock(password, &corrupt).is_err());
        assert!(Session::unlock(password, MAGIC).is_err());
        let empty = session.seal("").unwrap();
        assert!(Session::unlock(password, &empty).unwrap().1.is_empty());

        let folder = std::env::temp_dir().join(format!(
            "still-password-{}-{}",
            std::process::id(),
            crate::store::now()
        ));
        let mut library = Library::load(folder.clone()).unwrap();
        let entry = library.create(Kind::Note);
        entry.title = "Public label".into();
        entry.private = Some(blob);
        library.save().unwrap();
        let json = std::fs::read_to_string(folder.join("library.json")).unwrap();
        assert!(!json.contains("unique confidential text"));
        assert!(!json.contains(password));
        let restored = Library::load(folder.clone()).unwrap();
        let entry = restored.current().unwrap();
        assert!(entry.has_password());
        assert!(entry.body.is_empty());
        assert!(entry.matches("public label"));
        assert!(!entry.matches("unique confidential text"));
        assert_eq!(
            &*Session::unlock(password, entry.private.as_deref().unwrap())
                .unwrap()
                .1,
            body
        );
        std::fs::remove_dir_all(folder).unwrap();
    }
}
