//! On-demand, read-only detail panels. Their data stays outside the AI context.
use anyhow::{Result, bail, ensure};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::sync::LazyLock;

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Panel {
    Mounts,
    Docker,
    Processes,
}

impl Panel {
    pub fn command(self) -> &'static str {
        match self {
            Self::Mounts => {
                r#"export LC_ALL=C
echo PORTLIGHT_MOUNTS
if df -PTk / >/dev/null 2>&1; then df -PTk; else df -Pk; fi"#
            }
            Self::Docker => {
                r#"export LC_ALL=C
echo PORTLIGHT_DOCKER
command -v docker >/dev/null 2>&1 || exit 127
docker ps -a --format '{{.ID}}|{{.Names}}|{{.Image}}|{{.State}}|{{.Status}}|{{.Ports}}'"#
            }
            Self::Processes => {
                r#"export LC_ALL=C
echo PORTLIGHT_PROCESSES
ps -ww -eo pid=,user:24=,stat=,pcpu=,pmem=,rss=,etime=,comm= --sort=-pcpu"#
            }
        }
    }

    pub fn parse(
        self,
        stdout: &str,
        stderr: &str,
        exit: Option<u32>,
        truncated: bool,
    ) -> Result<Value> {
        let marker = match self {
            Self::Mounts => "PORTLIGHT_MOUNTS",
            Self::Docker => "PORTLIGHT_DOCKER",
            Self::Processes => bail!("进程列表需要逐行读取"),
        };
        let failed = exit.is_some_and(|v| v != 0);
        let detail = stderr.to_lowercase();
        if matches!(self, Self::Docker) && failed {
            if exit == Some(127) {
                bail!("未找到 Docker 命令，请检查是否已安装或已加入 PATH")
            }
            if detail.contains("permission denied") || detail.contains("access denied") {
                bail!("当前 SSH 账号无权读取 Docker 容器")
            }
            if detail.contains("daemon") || detail.contains("connect") {
                bail!("无法连接 Docker 服务，请检查服务状态及当前 Docker 上下文")
            }
        }
        let mut lines = stdout.lines().skip_while(|l| l.trim() != marker);
        ensure!(lines.next().is_some(), "服务器未返回有效监控数据");
        let mut rows = Vec::new();
        let mut partial = truncated || failed;
        let mut typed = false;
        if matches!(self, Self::Mounts) {
            let header = lines.next().unwrap_or_default();
            typed = header.split_whitespace().nth(1) == Some("Type");
        }
        for line in lines.filter(|l| !l.trim().is_empty()) {
            if rows.len() >= 2000 {
                partial = true;
                break;
            }
            let row = match self {
                Self::Mounts => mount(line, typed),
                Self::Docker => container(line),
                Self::Processes => unreachable!(),
            };
            if let Some(row) = row {
                rows.push(row)
            } else {
                partial = true
            }
        }
        ensure!(
            !rows.is_empty() || (matches!(self, Self::Docker) && !partial && exit == Some(0)),
            "无可用数据，请检查远程命令和账号权限"
        );
        Ok(json!({"rows":rows,"partial":partial}))
    }
}

fn mount(line: &str, typed: bool) -> Option<Value> {
    // Match numeric columns so whitespace in device names and mount paths is retained.
    static ROW: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^(.+?)\s+(\d+)\s+(\d+)\s+(-?\d+)\s+(\d+)%\s+(.+)$").unwrap());
    let fields = ROW.captures(line)?;
    let (device, kind) = if typed {
        let (name, kind) = fields[1].rsplit_once(char::is_whitespace)?;
        (name.trim_end(), kind)
    } else {
        (&fields[1], "—")
    };
    Some(json!({"device":device,"kind":kind,"path":&fields[6],
        "total":fields[2].parse::<u64>().ok()?,"used":fields[3].parse::<u64>().ok()?,
        "free":fields[4].parse::<i64>().ok()?,"percent":fields[5].parse::<u64>().ok()?}))
}
fn container(line: &str) -> Option<Value> {
    let mut f = line.splitn(6, '|');
    Some(
        json!({"id":f.next()?,"name":f.next()?,"image":f.next()?,"state":f.next()?,"status":f.next()?,"ports":f.next()?}),
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mounts_with_spaces_and_no_type() {
        let data = "banner\nPORTLIGHT_MOUNTS\nFilesystem Type 1024-blocks Used Available Capacity Mounted on\n/dev/sda1 ext4 1000 610 340 65% /app data\n//share/Office files   cifs 100 80 20 80% /mnt/共享 文件\n";
        let v = Panel::Mounts.parse(data, "", Some(0), false).unwrap();
        assert_eq!(v["rows"][0]["path"], "/app data");
        assert_eq!(v["rows"][1]["device"], "//share/Office files");
        assert_eq!(v["rows"][1]["kind"], "cifs");
        assert_eq!(
            mount("overlay 200 80 120 40% /", false).unwrap()["percent"],
            40
        );
    }
    #[test]
    fn docker_distinguishes_empty_denied_and_missing() {
        let data = "PORTLIGHT_DOCKER\n";
        assert_eq!(
            Panel::Docker.parse(data, "", Some(0), false).unwrap()["rows"],
            json!([])
        );
        assert!(
            Panel::Docker
                .parse(data, "permission denied", Some(1), false)
                .unwrap_err()
                .to_string()
                .contains("无权")
        );
        assert!(
            Panel::Docker
                .parse(data, "", Some(127), false)
                .unwrap_err()
                .to_string()
                .contains("未找到")
        );
        let v = container("aa|api|node:22|running|Up 7 hours|127.0.0.1:8080->80/tcp").unwrap();
        assert_eq!(v["state"], "running");
        assert_eq!(v["ports"], "127.0.0.1:8080->80/tcp");
    }
}
