//! The SSH command is fixed. Filtering and sorting only use a session's latest snapshot.
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

const PAGE: usize = 30;

#[derive(Serialize)]
struct Process {
    pid: u32,
    user: String,
    state: String,
    cpu: f64,
    mem: f64,
    rss: u64,
    elapsed: String,
    name: String,
}

impl Process {
    fn parse(line: &str) -> Option<Self> {
        let mut f = line.split_whitespace();
        let row = Self {
            pid: f.next()?.parse().ok()?,
            user: f.next()?.into(),
            state: f.next()?.into(),
            cpu: f.next()?.parse().ok()?,
            mem: f.next()?.parse().ok()?,
            rss: f.next()?.parse().ok()?,
            elapsed: f.next()?.into(),
            name: f.collect::<Vec<_>>().join(" "),
        };
        (!row.name.is_empty() && row.cpu.is_finite() && row.mem.is_finite()).then_some(row)
    }
    fn matches(&self, key: &str) -> bool {
        key.is_empty()
            || self.name.to_lowercase().contains(key)
            || self.user.to_lowercase().contains(key)
            || self.pid.to_string().contains(key)
    }
}

#[derive(Default)]
pub struct Snapshot {
    rows: Vec<Process>,
    partial: bool,
}

#[derive(Default)]
pub struct Reader {
    snapshot: Snapshot,
    buf: Vec<u8>,
    started: bool,
}

impl Reader {
    pub fn push(&mut self, bytes: &[u8]) -> Result<()> {
        for chunk in bytes.split_inclusive(|c| *c == b'\n') {
            ensure!(self.buf.len() + chunk.len() <= 8192, "进程记录过长");
            self.buf.extend_from_slice(chunk);
            if chunk.ends_with(b"\n") {
                let line = String::from_utf8_lossy(&self.buf);
                let line = line.trim();
                if !self.started {
                    self.started = line == "PORTLIGHT_PROCESSES";
                } else if !line.is_empty() {
                    if let Some(row) = Process::parse(line) {
                        // A Linux pid is limited to 22 bits. Reject a runaway peer.
                        ensure!(self.snapshot.rows.len() < 1 << 22, "进程数量异常");
                        self.snapshot.rows.push(row);
                    } else {
                        self.snapshot.partial = true;
                    }
                }
                self.buf.clear();
            }
        }
        Ok(())
    }
    pub fn finish(mut self, exit: Option<u32>) -> Result<Snapshot> {
        ensure!(
            exit == Some(0),
            "无法读取完整进程列表，请确认服务器支持 procps 的 ps 命令"
        );
        self.push(b"\n")?;
        ensure!(
            self.started && !self.snapshot.rows.is_empty(),
            "未收到有效进程数据"
        );
        Ok(self.snapshot)
    }
}

#[derive(Default, Deserialize)]
pub struct Query {
    pub(crate) needle: String,
    pub(crate) sort: String,
    pub(crate) ascending: bool,
    pub(crate) page: usize,
}

impl Snapshot {
    pub fn view(&self, q: &Query) -> Value {
        let needle = q.needle.trim().to_lowercase();
        let mut rows: Vec<_> = self.rows.iter().filter(|p| p.matches(&needle)).collect();
        let matches = rows.len();
        let pages = if needle.is_empty() {
            1
        } else {
            matches.div_ceil(PAGE).max(1)
        };
        let page = q.page.min(pages - 1);
        let compare = |a: &&Process, b: &&Process| {
            let order = match q.sort.as_str() {
                "pid" => a.pid.cmp(&b.pid),
                "name" => a.name.cmp(&b.name),
                "user" => a.user.cmp(&b.user),
                "state" => a.state.cmp(&b.state),
                "mem" => a.mem.total_cmp(&b.mem),
                "rss" => a.rss.cmp(&b.rss),
                "elapsed" => a
                    .elapsed
                    .len()
                    .cmp(&b.elapsed.len())
                    .then(a.elapsed.cmp(&b.elapsed)),
                _ => a.cpu.total_cmp(&b.cpu),
            };
            (if q.ascending { order } else { order.reverse() }).then(a.pid.cmp(&b.pid))
        };
        // Partition first so a large host only needs a full sort of the visible page.
        let start = page * PAGE;
        if start > 0 {
            rows.select_nth_unstable_by(start, compare);
        }
        let visible = &mut rows[start..];
        if visible.len() > PAGE {
            visible.select_nth_unstable_by(PAGE, compare);
        }
        let visible = &mut visible[..(matches - start).min(PAGE)];
        visible.sort_unstable_by(compare);
        json!({"rows":visible,"partial":self.partial,"page":page,"pages":pages,
               "total":self.rows.len(),"matches":matches,"filtered":!needle.is_empty()})
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn full_snapshot_across_chunks_and_pages() -> Result<()> {
        let mut r = Reader::default();
        r.push(b"banner\nPORTLIGHT_PRO")?;
        r.push(b"CESSES\nbad\n")?;
        for pid in 1..=15000 {
            let row = format!("{pid}  www  Sl  103.2 0.4 5152  01:02:03  worker pool {pid}\n");
            for chunk in row.as_bytes().chunks(13) {
                r.push(chunk)?
            }
        }
        r.push("20001 DbAdmin S 0.1 0.1 9 00:05 最后一个".as_bytes())?;
        let s = r.finish(Some(0))?;
        let mut q = Query::default();
        let first = s.view(&q);
        assert_eq!(first["rows"].as_array().unwrap().len(), 30);
        assert_eq!(first["rows"][0]["name"], "worker pool 1");
        assert_eq!(first["rows"][0]["cpu"], 103.2);
        assert_eq!(first["total"], 15001);
        assert_eq!(first["partial"], true);
        for needle in ["dbAdmin", "最后", "20001"] {
            q.needle = needle.into();
            let v = s.view(&q);
            assert_eq!(v["rows"][0]["pid"], 20001);
            assert_eq!(v["matches"], 1);
        }
        q.needle = "WORKER".into();
        q.page = 499;
        let last = s.view(&q);
        assert_eq!(last["pages"], 500);
        assert_eq!(last["rows"][29]["pid"], 15000);
        q.needle.clear();
        q.ascending = true;
        assert_eq!(s.view(&q)["rows"][0]["pid"], 20001);
        Ok(())
    }
}
