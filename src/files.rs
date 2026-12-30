use super::{Command, Profile, Ui};
use anyhow::{Context, Result, ensure};
use russh_sftp::{client::SftpSession, protocol::OpenFlags};
use serde_json::{Value, json};
use std::{
    io::{Read, Write},
    net::{SocketAddr, TcpStream, ToSocketAddrs},
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime},
};
use suppaftp::{FtpError, FtpStream, list::ListParser, types::FileType};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    sync::mpsc,
};
pub enum Job {
    List(String),
    Upload(String, PathBuf),
    Download(String, PathBuf),
}

fn clean(s: &str) -> bool {
    !s.is_empty() && !s.contains(['\0', '\r', '\n'])
}
fn valid_name(s: &str) -> bool {
    clean(s) && s != "." && s != ".." && !s.contains('/')
}
pub fn join(dir: &str, name: &str) -> Result<String> {
    ensure!(
        valid_name(name) && clean(dir) && dir.starts_with('/'),
        "无效文件路径"
    );
    Ok(format!("{}/{name}", dir.trim_end_matches('/')))
}
fn temp(local: &Path) -> Result<tempfile::NamedTempFile> {
    Ok(tempfile::NamedTempFile::new_in(
        local.parent().context("无效的保存目录")?,
    )?)
}
pub fn report(ui: &Ui, res: Result<Value>) {
    ui.send(res.unwrap_or_else(|e| json!({"type":"fileError","message":format!("{e:#}")})))
}
struct Progress<'a> {
    ui: &'a Ui,
    last: Instant,
    bytes: u64,
}
impl<'a> Progress<'a> {
    fn new(ui: &'a Ui) -> Self {
        Self {
            ui,
            last: Instant::now(),
            bytes: 0,
        }
    }
    fn add(&mut self, n: usize) -> Result<()> {
        ensure!(!self.ui.cancelled(), "已取消传输");
        self.bytes += n as u64;
        if self.last.elapsed() > Duration::from_millis(200) {
            self.ui.send(json!({"type":"progress","bytes":self.bytes}));
            self.last = Instant::now();
        }
        Ok(())
    }
    fn done(self) -> Value {
        json!({"type":"transferred","bytes":self.bytes})
    }
}
async fn copy_async(
    mut r: impl AsyncRead + Unpin,
    mut w: impl AsyncWrite + Unpin,
    ui: &Ui,
) -> Result<Value> {
    let mut progress = Progress::new(ui);
    let mut buf = vec![0; 65536];
    loop {
        let n = r.read(&mut buf).await?;
        if n == 0 {
            break;
        }
        w.write_all(&buf[..n]).await?;
        progress.add(n)?;
    }
    w.shutdown().await?;
    Ok(progress.done())
}
pub async fn sftp(s: &SftpSession, job: Job, ui: &Ui) -> Result<Value> {
    match job {
        Job::List(dir) => {
            let path = s.canonicalize(dir).await?;
            let entries=s.read_dir(path.clone()).await?.filter_map(|e|{
                let name=e.file_name();
                let m=e.metadata();
                valid_name(&name).then(||json!({"name":name,"dir":m.is_dir(),"size":m.size,"modified":m.mtime,"link":m.is_symlink()}))
            }).collect::<Vec<_>>();
            Ok(json!({"type":"listing","path":path,"entries":entries}))
        }
        Job::Upload(remote, local) => {
            let source = tokio::fs::File::open(local).await?;
            ensure!(source.metadata().await?.is_file(), "请选择普通文件");
            let target = s
                .open_with_flags(
                    remote.clone(),
                    OpenFlags::CREATE | OpenFlags::EXCLUDE | OpenFlags::WRITE,
                )
                .await
                .context("无法创建远程文件，请确认写入权限和文件是否重名")?;
            let res = copy_async(source, target, ui).await;
            if res.is_err() {
                let _ = s.remove_file(remote).await;
            }
            res
        }
        Job::Download(remote, local) => {
            let source = s.open(remote).await?;
            let tmp = temp(&local)?;
            let res = copy_async(source, tokio::fs::File::from_std(tmp.reopen()?), ui).await?;
            tmp.persist(local)?;
            Ok(res)
        }
    }
}
fn socket(addr: SocketAddr) -> std::io::Result<TcpStream> {
    let s = TcpStream::connect_timeout(&addr, Duration::from_secs(12))?;
    let idle = Some(Duration::from_secs(30));
    s.set_read_timeout(idle)?;
    s.set_write_timeout(idle)?;
    Ok(s)
}
pub fn ftp(
    p: Profile,
    password: String,
    mut rx: mpsc::UnboundedReceiver<Command>,
    ui: &Ui,
) -> Result<()> {
    let mut connected = None;
    for addr in (p.host.as_str(), p.port).to_socket_addrs()? {
        if ui.cancelled() {
            return Ok(());
        }
        if let Ok(s) = socket(addr) {
            connected = Some(s);
            break;
        }
    }
    let stream = connected.context("无法连接 FTP 服务器，请检查地址和端口")?;
    let ip = stream.peer_addr()?.ip();
    let mut f = FtpStream::connect_with_stream(stream)?.passive_stream_builder(move |addr| {
        socket(SocketAddr::new(ip, addr.port())).map_err(FtpError::ConnectionError)
    });
    if ui.cancelled() {
        return Ok(());
    }
    f.login(p.user, password).context("FTP 登录失败")?;
    f.transfer_type(FileType::Binary)?;
    ui.send(json!({"type":"connected"}));
    while let Some(cmd) = rx.blocking_recv() {
        if ui.cancelled() {
            break;
        }
        if let Command::Files(job) = cmd {
            report(ui, ftp_job(&mut f, job, ui));
        }
    }
    let _ = f.quit();
    Ok(())
}
fn ftp_list(f: &mut FtpStream) -> Result<Vec<Value>> {
    let rows = match f.mlsd(None) {
        Ok(rows) => rows
            .into_iter()
            .filter(|s| {
                !s.to_ascii_lowercase().contains("type=cdir;")
                    && !s.to_ascii_lowercase().contains("type=pdir;")
            })
            .map(|s| ListParser::parse_mlsd(&s))
            .collect::<Result<Vec<_>, _>>()?,
        Err(_) => f
            .list(None)?
            .into_iter()
            .filter(|s| !s.starts_with("total "))
            .map(|s| ListParser::parse_posix(&s).or_else(|_| ListParser::parse_dos(&s)))
            .collect::<Result<Vec<_>, _>>()?,
    };
    Ok(rows.iter().filter(|e|valid_name(e.name())).map(|e|json!({"name":e.name(),"dir":e.is_directory(),"size":e.size(),"modified":e.modified().duration_since(SystemTime::UNIX_EPOCH).ok().map(|d|d.as_secs()),"link":e.is_symlink()})).collect())
}
fn copy_sync(mut r: impl Read, mut w: impl Write, ui: &Ui) -> Result<Value> {
    let mut p = Progress::new(ui);
    let mut buf = vec![0; 65536];
    loop {
        let n = r.read(&mut buf)?;
        if n == 0 {
            break;
        }
        p.add(n)?;
        w.write_all(&buf[..n])?;
    }
    w.flush()?;
    Ok(p.done())
}
fn ftp_job(f: &mut FtpStream, job: Job, ui: &Ui) -> Result<Value> {
    match job {
        Job::List(dir) => {
            ensure!(clean(&dir), "无效目录");
            if dir != "." {
                f.cwd(dir)?;
            }
            let path = f.pwd()?;
            ensure!(clean(&path), "无效 FTP 路径");
            Ok(json!({"type":"listing","path":path,"entries":ftp_list(f)?}))
        }
        Job::Upload(remote, local) => {
            let (dir, name) = remote.rsplit_once('/').context("无效路径")?;
            f.cwd(if dir.is_empty() { "/" } else { dir })?;
            ensure!(
                !ftp_list(f)?.iter().any(|v| v["name"] == name) && f.size(&remote).is_err(),
                "已有同名文件，请先重命名"
            );
            let source = std::fs::File::open(local)?;
            ensure!(source.metadata()?.is_file(), "请选择普通文件");
            let mut target = f.put_with_stream(remote)?;
            let result = copy_sync(source, &mut target, ui);
            f.finalize_put_stream(target)?;
            result
        }
        Job::Download(remote, local) => {
            let mut tmp = temp(&local)?;
            let mut source = f.retr_as_stream(remote)?;
            let result = copy_sync(&mut source, &mut tmp, ui);
            f.finalize_retr_stream(source)?;
            let v = result?;
            tmp.persist(local)?;
            Ok(v)
        }
    }
}
#[test]
fn path_boundaries() {
    assert_eq!(join("/", "空 格.txt").unwrap(), "/空 格.txt");
    for s in ["..", "a/b", "/tmp/x", "line\r\nquit", ""] {
        assert!(join("/home", s).is_err());
    }
}
