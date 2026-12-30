use crate::vault;
use anyhow::{Context, Result, bail, ensure};
use regex::Regex;
use reqwest::{Url, redirect::Policy};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{sync::LazyLock, time::Duration};

pub const PROMPT: &str = include_str!("system_prompt.md");
const SERVICE: &str = "local.portlight.ssh.model";

#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Settings {
    pub endpoint: String,
    pub model: String,
    pub remember: bool,
    pub persist: bool,
}
impl Settings {
    pub fn normalize(&mut self) -> Result<()> {
        let mut u = Url::parse(self.endpoint.trim()).context("请输入完整的模型 API 地址")?;
        ensure!(
            u.username().is_empty()
                && u.password().is_none()
                && u.query().is_none()
                && u.fragment().is_none(),
            "请从地址中移除凭据、查询参数和片段"
        );
        let local = matches!(u.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
        ensure!(
            u.scheme() == "https" || (u.scheme() == "http" && local),
            "远程模型请使用 HTTPS，本机支持 HTTP"
        );
        let path = u.path().trim_end_matches('/');
        let path = if path.is_empty() {
            "/v1/chat/completions".into()
        } else if path.ends_with("/chat/completions") {
            path.to_owned()
        } else {
            format!("{path}/chat/completions")
        };
        u.set_path(&path);
        self.endpoint = u.into();
        self.model = self.model.trim().to_owned();
        ensure!(
            !self.model.is_empty() && self.model.len() <= 200,
            "请填写模型名称"
        );
        Ok(())
    }
    pub fn update_key(
        &self,
        old: &Settings,
        previous: &str,
        key: String,
        clear: bool,
    ) -> Result<String> {
        let next = if clear {
            String::new()
        } else if !key.trim().is_empty() {
            key.trim().to_string()
        } else if self.endpoint != old.endpoint {
            String::new()
        } else if old.remember {
            self.secret(previous)?
        } else {
            previous.to_owned()
        };
        ensure!(
            !next.contains(['\n', '\r']) && next.len() < 8192,
            "密钥格式不正确"
        );
        if self.remember {
            ensure!(!next.is_empty(), "请填写 API Key，或关闭系统凭据保存");
            vault::put(SERVICE, &self.endpoint, &next)?;
        }
        if old.remember && (!self.remember || self.endpoint != old.endpoint) {
            vault::delete(SERVICE, &old.endpoint)?;
        }
        Ok(next)
    }
    pub fn secret(&self, memory: &str) -> Result<String> {
        if self.remember && memory.is_empty() {
            return vault::get(SERVICE, &self.endpoint).context("无法读取模型密钥，请重新配置");
        }
        Ok(memory.into())
    }
}
pub fn scrub(input: &str) -> String {
    static KEY: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?is)-----BEGIN [^-]*PRIVATE KEY-----.*?(?:-----END [^-]*PRIVATE KEY-----|$)")
            .unwrap()
    });
    static TOKEN: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?i)(?:\b(?:bearer|basic)\s+[^\s,"]+|\b(?:pass(?:word|wd)?|secret|token|api[_-]?key|authorization|cookie)["']?\s*[:=]\s*[^\r\n,]+|\bsk-[a-zA-Z0-9_-]{12,})"#).unwrap()
    });
    TOKEN
        .replace_all(&KEY.replace_all(input, "[已隐藏私钥]"), "[已隐藏凭据]")
        .into_owned()
}

#[derive(Clone)]
pub struct Model {
    settings: Settings,
    key: String,
    client: reqwest::Client,
}
impl Model {
    pub fn new(mut settings: Settings, memory: &str) -> Result<Self> {
        settings.normalize()?;
        let key = settings.secret(memory)?;
        Ok(Self {
            settings,
            key,
            client: reqwest::Client::builder()
                .connect_timeout(Duration::from_secs(12))
                .timeout(Duration::from_secs(100))
                .redirect(Policy::none())
                .build()?,
        })
    }
    pub async fn complete(&self, messages: &[Value]) -> Result<String> {
        let mut request = self.client.post(&self.settings.endpoint).json(&json!({
            "model":self.settings.model,"messages":messages,"stream":false
        }));
        if !self.key.is_empty() {
            request = request.bearer_auth(&self.key);
        }
        let mut resp = request
            .send()
            .await
            .context("模型请求失败，请检查地址与网络")?;
        let status = resp.status();
        if !status.is_success() {
            let hint = match status.as_u16() {
                401 | 403 => "请检查 API Key 和模型权限",
                404 => "请检查接口地址和模型名",
                429 => "请求过于频繁或额度不足",
                400 | 422 => "请检查模型是否支持 Chat Completions 及上下文长度",
                _ => "请检查模型服务状态",
            };
            bail!("HTTP {status}，{hint}");
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = resp.chunk().await? {
            ensure!(bytes.len() + chunk.len() <= 2_000_000, "模型响应过大");
            bytes.extend_from_slice(&chunk);
        }
        let v: Value = serde_json::from_slice(&bytes).context("模型未返回有效 JSON")?;
        let text = v["choices"][0]["message"]["content"]
            .as_str()
            .context("未找到回答，请使用兼容 Chat Completions 的接口")?
            .trim();
        ensure!(
            !text.is_empty() && text.len() <= 64000,
            "回答为空或过长，请缩小问题范围"
        );
        Ok(text.into())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn endpoints_and_keys() {
        let mut s = Settings {
            endpoint: "http://127.0.0.1:11434/v1/".into(),
            model: "local".into(),
            ..Default::default()
        };
        s.normalize().unwrap();
        s.normalize().unwrap();
        assert_eq!(s.endpoint, "http://127.0.0.1:11434/v1/chat/completions");
        let old = s.clone();
        s.endpoint = "https://other.test".into();
        s.normalize().unwrap();
        assert_eq!(s.update_key(&old, "foo", String::new(), false).unwrap(), "");
        for bad in [
            "http://remote.test",
            "https://user:secret@remote.test",
            "https://remote.test/v1?key=test",
            "file:///test",
        ] {
            s.endpoint = bad.into();
            assert!(s.normalize().is_err());
        }
        assert!(
            !scrub(
                "password=foo\nAuthorization: Bearer foo\n-----BEGIN OPENSSH PRIVATE KEY-----\nfoo"
            )
            .contains("foo")
        );
    }
}
