//! Server passwords have a separate Keychain service from model credentials.
use super::{Book, Profile};
use crate::vault;
use anyhow::{Context, Result, ensure};
use serde_json::json;

const SERVICE: &str = "local.portlight.server-login";

trait Vault {
    fn get(&self, account: &str) -> Result<String>;
    fn set(&self, account: &str, password: &str) -> Result<()>;
    fn delete(&self, account: &str) -> Result<()>;
}

struct Keychain;
impl Vault for Keychain {
    fn get(&self, account: &str) -> Result<String> {
        vault::get(SERVICE, account).context("无法读取登录凭据，请手动输入登录密码")
    }
    fn set(&self, account: &str, password: &str) -> Result<()> {
        vault::put(SERVICE, account, password)
    }
    fn delete(&self, account: &str) -> Result<()> {
        vault::delete(SERVICE, account)
    }
}

impl Profile {
    fn account(&self) -> String {
        json!([
            self.protocol,
            self.user,
            self.host.to_lowercase(),
            self.port,
            self.login_pin
        ])
        .to_string()
    }
}

impl Book {
    fn pin(&self, p: &Profile) -> Result<String> {
        if p.protocol == "ftp" {
            return Ok(String::new());
        }
        self.hosts
            .get(&p.server())
            .filter(|pin| !pin.is_empty())
            .cloned()
            .context("缺少服务器指纹，请手动连接并核对指纹")
    }

    pub fn reconnect(&self, target: &Profile) -> Result<(Profile, String)> {
        self.lookup(target, &Keychain)
    }
    fn lookup(&self, target: &Profile, vault: &impl Vault) -> Result<(Profile, String)> {
        let p = self
            .profiles
            .iter()
            .find(|p| p.id() == target.id())
            .context("连接已移除")?;
        p.validate()?;
        ensure!(
            p.key.is_empty() && p.login_pin.as_ref() == Some(&self.pin(p)?),
            "无匹配的已保存密码，请手动登录"
        );
        Ok((p.clone(), vault.get(&p.account())?))
    }

    // Only called after authentication, or from an explicit password-management action.
    fn update(&mut self, mut p: Profile, password: Option<&str>, vault: &impl Vault) -> Result<()> {
        p.validate()?;
        p.login_pin = None;
        let old = self
            .profiles
            .iter()
            .find(|entry| entry.id() == p.id() && entry.login_pin.is_some());
        if let Some(value) = password {
            ensure!(
                p.key.is_empty() && !value.is_empty(),
                "请填写登录密码，私钥口令无法保存"
            );
            ensure!(
                p.protocol != "ftp" || !value.contains(['\0', '\r', '\n']),
                "FTP 密码不能包含换行符"
            );
            p.login_pin = Some(self.pin(&p)?);
            vault.set(&p.account(), value)?;
        }
        if let Some(old) = old
            && old.account() != p.account()
        {
            vault.delete(&old.account())?;
        }
        self.profiles.retain(|entry| entry.id() != p.id());
        self.profiles.insert(0, p);
        Ok(())
    }
    pub fn save_profile(&mut self, p: Profile, password: Option<&str>) -> Result<()> {
        self.update(p, password, &Keychain)?;
        self.save()
    }
    pub fn forget(&mut self, target: &Profile) -> Result<()> {
        let index = self
            .profiles
            .iter()
            .position(|p| p.id() == target.id())
            .context("连接已移除")?;
        let p = &self.profiles[index];
        if p.login_pin.is_some() {
            Keychain.delete(&p.account())?
        }
        self.profiles.remove(index);
        self.save()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::{cell::RefCell, collections::HashMap};
    #[derive(Default)]
    struct Memory(RefCell<HashMap<String, String>>);
    impl Vault for Memory {
        fn get(&self, key: &str) -> Result<String> {
            self.0.borrow().get(key).cloned().context("missing")
        }
        fn set(&self, key: &str, password: &str) -> Result<()> {
            self.0.borrow_mut().insert(key.into(), password.into());
            Ok(())
        }
        fn delete(&self, key: &str) -> Result<()> {
            self.0.borrow_mut().remove(key);
            Ok(())
        }
    }
    pub fn saved_login(p: Profile, pin: String, password: &str) -> Result<(Profile, String)> {
        let v = Memory::default();
        let mut b = Book::default();
        b.hosts.insert(p.server(), pin);
        b.update(p.clone(), Some(password), &v)?;
        let reloaded: Book = serde_json::from_slice(&serde_json::to_vec(&b)?)?;
        reloaded.lookup(&p, &v)
    }

    #[test]
    fn passwords_stay_outside_book_and_follow_verified_host() -> Result<()> {
        let v = Memory::default();
        let mut b = Book::default();
        let mut p: Profile = serde_json::from_value(
            json!({"name":"","protocol":"ssh","host":"Example","port":22,"user":"dev","key":""}),
        )?;
        assert!(b.update(p.clone(), Some("fixture-secret"), &v).is_err());
        b.hosts.insert(p.server(), "fingerprint".into());
        b.update(p.clone(), Some("fixture-secret"), &v)?;
        let data = serde_json::to_string(&b)?;
        assert!(!data.contains("fixture-secret"));
        let mut b: Book = serde_json::from_str(&data)?;
        p.host = "example".into();
        assert_eq!(b.lookup(&p, &v)?.1, "fixture-secret");
        p.user = "other".into();
        assert!(b.lookup(&p, &v).is_err());
        p.user = "dev".into();
        b.hosts.insert(p.server(), "changed".into());
        assert!(b.lookup(&p, &v).is_err());
        b.update(p.clone(), Some("replacement"), &v)?;
        assert_eq!(b.lookup(&p, &v)?.1, "replacement");
        assert_eq!(v.0.borrow().len(), 1);
        b.update(p.clone(), None, &v)?;
        assert!(b.lookup(&p, &v).is_err());
        assert!(v.0.borrow().is_empty());
        p.key = "identity".into();
        assert!(b.update(p, Some("passphrase"), &v).is_err());
        Ok(())
    }
}
