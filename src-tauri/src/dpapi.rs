//! Windows DPAPI：把只该给当前 Windows 用户看的小块数据加密后落盘。
//!
//! 两处用得上：WebDAV 密码（`sync.secret`）与 Windows Hello 材料（`hello.secret`）。
//!
//! 边界必须说清：DPAPI 绑定的是「当前 Windows 账户」，不是「当前这次登录会话」。
//! 同账户下跑的其它进程可以调 `CryptUnprotectData` 解开这些数据——它挡的是
//! 「别的用户」「文件被拷到别的机器」「离线扒盘」，不是本账户里的恶意软件。

#[cfg(windows)]
pub(crate) fn dpapi_protect(plain: &[u8]) -> Result<Vec<u8>, String> {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CryptProtectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };
    unsafe {
        let mut input = CRYPT_INTEGER_BLOB {
            cbData: plain.len() as u32,
            pbData: plain.as_ptr() as *mut u8,
        };
        let mut out = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
        let ok = CryptProtectData(
            &mut input,
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out,
        );
        if ok == 0 {
            return Err(format!("DPAPI 加密失败：{}", std::io::Error::last_os_error()));
        }
        let bytes = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        LocalFree(out.pbData as *mut core::ffi::c_void);
        Ok(bytes)
    }
}

#[cfg(windows)]
pub(crate) fn dpapi_unprotect(cipher: &[u8]) -> Result<Vec<u8>, String> {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };
    unsafe {
        let mut input = CRYPT_INTEGER_BLOB {
            cbData: cipher.len() as u32,
            pbData: cipher.as_ptr() as *mut u8,
        };
        let mut out = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
        let ok = CryptUnprotectData(
            &mut input,
            std::ptr::null_mut(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out,
        );
        if ok == 0 {
            return Err("DPAPI 解密失败（换过 Windows 账号或配置文件被拷到别的机器）".into());
        }
        let bytes = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        LocalFree(out.pbData as *mut core::ffi::c_void);
        Ok(bytes)
    }
}

#[cfg(not(windows))]
pub(crate) fn dpapi_protect(_plain: &[u8]) -> Result<Vec<u8>, String> {
    Err("当前平台不支持 DPAPI".into())
}

#[cfg(not(windows))]
pub(crate) fn dpapi_unprotect(_cipher: &[u8]) -> Result<Vec<u8>, String> {
    Err("当前平台不支持 DPAPI".into())
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_binds_to_user() {
        let plain = b"hello-secret-material";
        let cipher = dpapi_protect(plain).unwrap();
        assert_ne!(&cipher[..], &plain[..], "密文不该等于明文");
        assert_eq!(dpapi_unprotect(&cipher).unwrap(), plain);
    }

    #[test]
    fn tampered_cipher_is_rejected() {
        let mut cipher = dpapi_protect(b"abc").unwrap();
        let last = cipher.len() - 1;
        cipher[last] ^= 0xff;
        assert!(dpapi_unprotect(&cipher).is_err());
    }
}