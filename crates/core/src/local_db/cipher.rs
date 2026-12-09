use windows::{
    Win32::{
        Foundation::{HLOCAL, LocalFree},
        Security::Cryptography::{
            CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
        },
    },
    core::w,
};

pub trait CredentialCipher: Send + Sync {
    fn protect(&self, bytes: &mut [u8]) -> Result<Vec<u8>, String>;
    fn unprotect(&self, bytes: &mut [u8]) -> Result<Vec<u8>, String>;
}

pub struct DpapiCipher;

impl CredentialCipher for DpapiCipher {
    fn protect(&self, bytes: &mut [u8]) -> Result<Vec<u8>, String> {
        dpapi_crypt(bytes, true)
    }

    fn unprotect(&self, bytes: &mut [u8]) -> Result<Vec<u8>, String> {
        dpapi_crypt(bytes, false)
    }
}

pub fn decrypt_cookie(
    cipher: &dyn CredentialCipher,
    mut encrypted: Vec<u8>,
) -> Result<String, String> {
    let plaintext = cipher.unprotect(&mut encrypted)?;
    String::from_utf8(plaintext).map_err(|_| "本机凭据损坏，请重新扫码".into())
}

pub fn encrypt_cookie(cipher: &dyn CredentialCipher, cookie: String) -> Result<Vec<u8>, String> {
    let mut plaintext = cookie.into_bytes();
    let encrypted = cipher.protect(&mut plaintext);
    plaintext.fill(0);
    encrypted
}

#[expect(
    unsafe_code,
    reason = "DPAPI returns a Windows-owned buffer that must be copied and freed"
)]
fn dpapi_crypt(bytes: &mut [u8], protect: bool) -> Result<Vec<u8>, String> {
    let input = CRYPT_INTEGER_BLOB {
        cbData: bytes.len().try_into().map_err(|_| "凭据过大")?,
        pbData: bytes.as_mut_ptr(),
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    unsafe {
        let result = if protect {
            CryptProtectData(
                &raw const input,
                w!("Genshin-Go account authorization"),
                None,
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &raw mut output,
            )
        } else {
            CryptUnprotectData(
                &raw const input,
                None,
                None,
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &raw mut output,
            )
        };
        result.map_err(|_| {
            "Windows 无法保护或解密凭据，请使用原 Windows 用户；需要时重新扫码".to_owned()
        })?;
        let buffer = std::slice::from_raw_parts_mut(output.pbData, output.cbData as usize);
        let copied = buffer.to_vec();
        buffer.fill(0);
        let _ = LocalFree(Some(HLOCAL(output.pbData.cast())));
        Ok(copied)
    }
}

#[cfg(any(test, feature = "test-support"))]
pub struct XorTestCipher;

#[cfg(any(test, feature = "test-support"))]
impl XorTestCipher {
    const HEADER: &'static [u8] = b"GGTEST01";
    const KEY: u8 = 0x5A;
}

#[cfg(any(test, feature = "test-support"))]
impl CredentialCipher for XorTestCipher {
    fn protect(&self, bytes: &mut [u8]) -> Result<Vec<u8>, String> {
        let mut out = Vec::with_capacity(Self::HEADER.len() + bytes.len());
        out.extend_from_slice(Self::HEADER);
        out.extend(bytes.iter().map(|byte| byte ^ Self::KEY));
        Ok(out)
    }

    fn unprotect(&self, bytes: &mut [u8]) -> Result<Vec<u8>, String> {
        let body = bytes
            .strip_prefix(Self::HEADER)
            .ok_or_else(|| "本机凭据损坏，请重新扫码".to_owned())?;
        Ok(body.iter().map(|byte| byte ^ Self::KEY).collect())
    }
}

#[cfg(any(test, feature = "test-support"))]
pub struct ToggleFailingCipher {
    fail_protect: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

#[cfg(any(test, feature = "test-support"))]
impl ToggleFailingCipher {
    pub fn new() -> (Self, std::sync::Arc<std::sync::atomic::AtomicBool>) {
        let flag = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        (
            Self {
                fail_protect: std::sync::Arc::clone(&flag),
            },
            flag,
        )
    }
}

#[cfg(any(test, feature = "test-support"))]
impl CredentialCipher for ToggleFailingCipher {
    fn protect(&self, bytes: &mut [u8]) -> Result<Vec<u8>, String> {
        if self.fail_protect.load(std::sync::atomic::Ordering::Acquire) {
            return Err("授权数据库不可写".into());
        }
        XorTestCipher.protect(bytes)
    }

    fn unprotect(&self, bytes: &mut [u8]) -> Result<Vec<u8>, String> {
        XorTestCipher.unprotect(bytes)
    }
}
