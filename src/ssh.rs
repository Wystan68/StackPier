use super::{Command, Message, Profile, Ui, files, inventory::Panel, metrics};
use anyhow::{Context, Result, bail, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use russh::{
    ChannelMsg, client,
    keys::{HashAlg, PrivateKeyWithHashAlg, PublicKeyOrCertificate, load_secret_key},
};
use russh_sftp::client::SftpSession;
use serde_json::json;
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::{
    sync::{mpsc, oneshot},
    task::JoinSet,
    time::{sleep, timeout},
};

struct Verify {
    ui: Ui,
    known: Option<String>,
}
impl client::Handler for Verify {
    type Error = anyhow::Error;
    async fn check_server_key(&mut self, key: &PublicKeyOrCertificate) -> Result<bool> {
        let fp = key.public_key().fingerprint(HashAlg::Sha256).to_string();
        if let Some(known) = &self.known {
            ensure!(
                *known == fp,
                "服务器指纹已变化，连接被阻止。已记录 {known}，当前 {fp}"
            );
            return Ok(true);
        }
        let (sender, receiver) = oneshot::channel();
        self.ui.post(Message::Trust(self.ui.id, fp.clone(), sender));
        let accepted = receiver.await.unwrap_or(false);
        if accepted {
            self.known = Some(fp)
        }
        Ok(accepted)
    }
}
type Handle = client::Handle<Verify>;
const LIMIT: Duration = Duration::from_secs(15);

pub async fn run(
    p: Profile,
    password: String,
    known: Option<String>,
    mut input: mpsc::UnboundedReceiver<Command>,
    ui: &Ui,
) -> Result<()> {
    let mut config = client::Config::default();
    config.keepalive_interval = Some(Duration::from_secs(20));
    config.keepalive_max = 3;
    let sock = timeout(
        LIMIT,
        tokio::net::TcpStream::connect((p.host.as_str(), p.port)),
    )
    .await
    .context("连接超时")??;
    let mut ssh = timeout(
        Duration::from_secs(120),
        client::connect_stream(
            Arc::new(config),
            sock,
            Verify {
                ui: ui.clone(),
                known,
            },
        ),
    )
    .await
    .context("SSH 握手或指纹确认超时")??;
    let auth = if p.key.is_empty() {
        timeout(LIMIT, ssh.authenticate_password(p.user, password)).await??
    } else {
        let key = tokio::task::spawn_blocking(move || {
            load_secret_key(p.key, (!password.is_empty()).then_some(password.as_str()))
        })
        .await?
        .context("私钥读取失败，请检查文件和口令")?;
        let hash = timeout(LIMIT, ssh.best_supported_rsa_hash())
            .await??
            .flatten();
        timeout(
            LIMIT,
            ssh.authenticate_publickey(p.user, PrivateKeyWithHashAlg::new(Arc::new(key), hash)),
        )
        .await??
    };
    ensure!(auth.success(), "SSH 认证失败，请检查用户名、密码或私钥");
    let ssh = Arc::new(ssh);
    let mut terminal = timeout(LIMIT, ssh.channel_open_session()).await??;
    terminal
        .request_pty(true, "xterm-256color", 100, 26, 0, 0, &[])
        .await?;
    terminal.request_shell(true).await?;
    let mut workers = JoinSet::new();
    let mut inspections = JoinSet::new();
    let (tx, rx) = mpsc::unbounded_channel();
    let (diag, mut commands) = mpsc::unbounded_channel::<(
        super::agent::Check,
        oneshot::Sender<Result<serde_json::Value>>,
    )>();
    let client = ssh.clone();
    // Serialize checks per host without blocking its interactive terminal or SFTP.
    workers.spawn(async move {
        while let Some((kind, mut reply)) = commands.recv().await {
            if reply.is_closed() {
                continue;
            }
            tokio::select! {
                _ = reply.closed() => (),
                res = timeout(Duration::from_secs(8), diagnose(&client, kind)) => {
                    let _ = reply.send(res.unwrap_or_else(|_| Err(anyhow::anyhow!("检查超时"))));
                }
            }
        }
    });
    workers.spawn(monitor(ssh.clone(), ui.clone()));
    workers.spawn(sftp_worker(ssh.clone(), ui.clone(), rx));
    ui.send(json!({"type":"connected"}));
    loop {
        tokio::select! {
            message=terminal.wait()=>match message{
                Some(ChannelMsg::Data{data})|Some(ChannelMsg::ExtendedData{data,..})=>{
                    ui.send(json!({"type":"output","bytes":STANDARD.encode(&data)}));
                }
                Some(ChannelMsg::Failure)=>bail!("服务器拒绝了交互式终端请求"),
                Some(ChannelMsg::Close)|None=>break,
                _=>()
            },
            cmd=input.recv()=>match cmd{
                Some(Command::Inspect(panel))=>{
                    if inspections.len()<3{
                        inspections.spawn(inspect(ssh.clone(),ui.clone(),panel));
                    }else{
                        ui.send(json!({"type":"inventory","panel":panel,"error":"查询繁忙，请稍后刷新"}));
                    }
                }
                Some(Command::Check(kind,reply))=>{let _=diag.send((kind,reply));}
                Some(Command::Input(s))=>terminal.data(s.as_bytes()).await?,
                Some(Command::Resize(cols,rows))=>terminal.window_change(cols,rows,0,0).await?,
                Some(Command::Files(job))=>tx.send(job).map_err(|_|anyhow::anyhow!("文件通道已关闭"))?,
                None=>break
            },
            Some(_)=inspections.join_next()=>(),
            Some(res)=workers.join_next()=>{res?;break;}
        }
    }
    let _ = ssh
        .disconnect(russh::Disconnect::ByApplication, "", "")
        .await;
    Ok(())
}

async fn sftp_worker(ssh: Arc<Handle>, ui: Ui, mut rx: mpsc::UnboundedReceiver<files::Job>) {
    let mut client = None;
    while let Some(job) = rx.recv().await {
        let res = async {
            if client.is_none() {
                let s = timeout(LIMIT, async {
                    let c = ssh.channel_open_session().await?;
                    c.request_subsystem(true, "sftp").await?;
                    Ok::<_, anyhow::Error>(SftpSession::new(c.into_stream()).await?)
                })
                .await
                .context("SFTP 初始化超时")??;
                s.set_timeout(30);
                client = Some(s);
            }
            files::sftp(client.as_ref().unwrap(), job, &ui).await
        }
        .await;
        if res.is_err() {
            client = None;
        }
        files::report(&ui, res);
    }
}
async fn read_stats(ssh: &Handle) -> Result<String> {
    let mut c = ssh.channel_open_session().await?;
    c.exec(true, metrics::COMMAND).await?;
    let mut output = Vec::new();
    while let Some(msg) = c.wait().await {
        match msg {
            ChannelMsg::Data { data } => {
                ensure!(output.len() + data.len() <= 1024 * 1024, "监控响应过长");
                output.extend_from_slice(&data);
            }
            ChannelMsg::Failure => bail!("服务器拒绝监控命令"),
            ChannelMsg::Eof | ChannelMsg::Close => break,
            _ => (),
        }
    }
    Ok(String::from_utf8(output)?)
}
async fn monitor(ssh: Arc<Handle>, ui: Ui) {
    let mut sampler = metrics::Sampler::default();
    loop {
        let res = async {
            let raw = timeout(Duration::from_secs(8), read_stats(&ssh)).await??;
            sampler.sample(&raw, Instant::now())
        }
        .await;
        let delay = match res {
            Ok(sample) => {
                ui.send(json!({"type":"stats","data":sample}));
                3
            }
            Err(e) => {
                ui.send(json!({"type":"statsError","message":e.to_string()}));
                20
            }
        };
        sleep(Duration::from_secs(delay)).await;
    }
}

struct Capture {
    output: String,
    error: String,
    exit: Option<u32>,
    truncated: bool,
}

// The command is fixed by the caller's enum. Never interpolate server or UI text.
async fn capture(ssh: &Handle, command: &'static str, limit: usize) -> Result<Capture> {
    let mut c = ssh.channel_open_session().await?;
    c.exec(true, command).await?;
    c.eof().await?;
    let mut output = Vec::new();
    let mut error = Vec::new();
    let mut truncated = false;
    let mut exit = None;
    while let Some(msg) = c.wait().await {
        match msg {
            ChannelMsg::Data { data } => {
                let n = (limit - output.len()).min(data.len());
                output.extend_from_slice(&data[..n]);
                truncated |= n < data.len();
            }
            ChannelMsg::ExtendedData { data, .. } => {
                let n = (4096 - error.len()).min(data.len());
                error.extend_from_slice(&data[..n]);
                truncated |= n < data.len();
            }
            ChannelMsg::ExitStatus { exit_status } => exit = Some(exit_status),
            ChannelMsg::Failure => bail!("服务器拒绝只读查询"),
            ChannelMsg::Close => break,
            _ => (),
        }
    }
    if truncated && output.len() == limit && !output.ends_with(b"\n") && limit > 4096 {
        output.truncate(output.iter().rposition(|b| *b == b'\n').unwrap_or(0));
    }
    Ok(Capture {
        output: String::from_utf8_lossy(&output).into_owned(),
        error: String::from_utf8_lossy(&error).into_owned(),
        exit,
        truncated,
    })
}

async fn read_processes(ssh: &Handle) -> Result<super::processes::Snapshot> {
    let mut c = ssh.channel_open_session().await?;
    c.exec(true, Panel::Processes.command()).await?;
    c.eof().await?;
    let mut reader = super::processes::Reader::default();
    let mut exit = None;
    while let Some(msg) = c.wait().await {
        match msg {
            ChannelMsg::Data { data } => reader.push(&data)?,
            ChannelMsg::ExitStatus { exit_status } => exit = Some(exit_status),
            ChannelMsg::Failure => bail!("服务器拒绝读取进程"),
            ChannelMsg::Close => break,
            _ => (),
        }
    }
    reader.finish(exit)
}

async fn inspect(ssh: Arc<Handle>, ui: Ui, panel: Panel) {
    if matches!(panel, Panel::Processes) {
        match timeout(Duration::from_secs(8), read_processes(&ssh))
            .await
            .context("读取进程超时，请稍后重试")
            .and_then(|v| v)
        {
            Ok(snapshot) => ui.post(Message::Processes(ui.id, snapshot)),
            Err(e) => ui.send(json!({"type":"inventory","panel":panel,"error":format!("{e:#}")})),
        }
        return;
    }
    let result = async {
        let raw = timeout(
            Duration::from_secs(8),
            capture(&ssh, panel.command(), 512 * 1024),
        )
        .await
        .context("读取超时，请稍后重试")??;
        panel.parse(&raw.output, &raw.error, raw.exit, raw.truncated)
    }
    .await;
    let mut reply = json!({"type":"inventory","panel":panel});
    match result {
        Ok(data) => reply["data"] = data,
        Err(e) => reply["error"] = json!(format!("{e:#}")),
    }
    ui.send(reply);
}

async fn diagnose(ssh: &Handle, kind: super::agent::Check) -> Result<serde_json::Value> {
    let raw = capture(ssh, kind.command(), 4096).await?;
    let mut bytes = raw.output.into_bytes();
    bytes.extend_from_slice(raw.error.as_bytes());
    let truncated = raw.truncated || bytes.len() > 4096;
    bytes.truncate(4096);
    Ok(
        json!({"exit":raw.exit,"output":super::model::scrub(&String::from_utf8_lossy(&bytes)),"truncated":truncated}),
    )
}
