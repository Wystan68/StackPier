//! Platform credential stores. Keep the original macOS service and account names.
#[cfg(target_os = "macos")]
mod native {
    use anyhow::{Context, Result};
    use security_framework::passwords::{
        delete_generic_password, get_generic_password, set_generic_password,
    };
    pub fn get(service: &str, account: &str) -> Result<String> {
        let bytes = get_generic_password(service, account).context("无法访问 macOS 钥匙串")?;
        String::from_utf8(bytes).map_err(|_| anyhow::anyhow!("凭据格式错误"))
    }
    pub fn put(service: &str, account: &str, secret: &str) -> Result<()> {
        set_generic_password(service, account, secret.as_bytes()).context("无法写入 macOS 钥匙串")
    }
    pub fn delete(service: &str, account: &str) -> Result<()> {
        if let Err(e) = delete_generic_password(service, account)
            && e.code() != -25300
        {
            return Err(e).context("无法删除 macOS 钥匙串记录");
        }
        Ok(())
    }
}
#[cfg(windows)]
mod native {
    use anyhow::{Context, Result, ensure};
    use sha2::{Digest, Sha256};
    use windows_sys::Win32::{Foundation::ERROR_NOT_FOUND, Security::Credentials::*};

    // Windows target names ignore case, while SSH users and URL paths can be case sensitive.
    fn target(service: &str, account: &str) -> Vec<u16> {
        format!(
            "StackPier/{service}/{:x}",
            Sha256::digest(account.as_bytes())
        )
        .encode_utf16()
        .chain([0])
        .collect()
    }
    pub fn put(service: &str, account: &str, secret: &str) -> Result<()> {
        let mut name = target(service, account);
        ensure!(
            secret.len() <= CRED_MAX_CREDENTIAL_BLOB_SIZE as usize,
            "凭据超过 Windows 凭据管理器的大小限制"
        );
        let item = CREDENTIALW {
            Type: CRED_TYPE_GENERIC,
            TargetName: name.as_mut_ptr(),
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            CredentialBlobSize: secret.len() as u32,
            CredentialBlob: secret.as_ptr().cast_mut(),
            ..Default::default()
        };
        // CredWriteW copies both input buffers before returning.
        if unsafe { CredWriteW(&item, 0) } == 0 {
            return Err(std::io::Error::last_os_error()).context("无法写入 Windows 凭据管理器");
        }
        Ok(())
    }
    pub fn get(service: &str, account: &str) -> Result<String> {
        let name = target(service, account);
        let mut ptr = std::ptr::null_mut();
        if unsafe { CredReadW(name.as_ptr(), CRED_TYPE_GENERIC, 0, &mut ptr) } == 0 {
            return Err(std::io::Error::last_os_error()).context("无法读取 Windows 凭据管理器");
        }
        // CredReadW returns a single owned allocation. Copy its length-delimited blob before freeing.
        unsafe {
            let item = &*ptr;
            let result = if item.CredentialBlob.is_null() || item.CredentialBlobSize == 0 {
                Err(anyhow::anyhow!("系统凭据为空"))
            } else {
                std::str::from_utf8(std::slice::from_raw_parts(
                    item.CredentialBlob,
                    item.CredentialBlobSize as usize,
                ))
                .map(str::to_owned)
                .context("凭据格式错误")
            };
            CredFree(ptr.cast());
            result
        }
    }
    pub fn delete(service: &str, account: &str) -> Result<()> {
        let name = target(service, account);
        if unsafe { CredDeleteW(name.as_ptr(), CRED_TYPE_GENERIC, 0) } == 0 {
            let err = std::io::Error::last_os_error();
            if err.raw_os_error() != Some(ERROR_NOT_FOUND as i32) {
                return Err(err).context("无法删除 Windows 凭据");
            }
        }
        Ok(())
    }
}
pub use native::{delete, get, put};
