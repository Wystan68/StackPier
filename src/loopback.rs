use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use files::Job;
use std::{
    io::{BufRead, BufReader},
    process::{Child, Stdio},
    time::Duration,
};
struct Server(Child);
impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
#[tokio::test(flavor = "multi_thread")]
#[ignore = "requires tests/servers.py with asyncssh and pyftpdlib"]
async fn round_trip() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut server = Server(
        std::process::Command::new("python3")
            .arg("tests/servers.py")
            .arg(dir.path())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?,
    );
    let line = BufReader::new(server.0.stdout.take().unwrap())
        .lines()
        .next()
        .context("test fixture failed")??;
    let ports = line
        .split_whitespace()
        .map(str::parse::<u16>)
        .collect::<Result<Vec<_>, _>>()?;
    let local = tempfile::tempdir()?;
    let data = (0..230000).map(|v| (v % 256) as u8).collect::<Vec<_>>();
    let source = local.path().join("input");
    std::fs::write(&source, &data)?;
    let mut verified_login = None;
    for (mode, port) in [
        ("ssh", ports[0]),
        ("reconnect", ports[0]),
        ("ftp", ports[1]),
        ("key", ports[0]),
        ("changed", ports[0]),
    ] {
        let (events, mut replies) = mpsc::unbounded_channel();
        let ui = Ui {
            dispatch: Arc::new(move |m| {
                let _ = events.send(m);
            }),
            id: 0,
            cancel: Arc::default(),
        };
        let (tx, rx) = mpsc::unbounded_channel();
        let p = Profile {
            login_pin: None,
            name: String::new(),
            host: "127.0.0.1".into(),
            port,
            user: "test".into(),
            protocol: if mode == "ftp" { "ftp" } else { "ssh" }.into(),
            key: if mode == "key" {
                dir.path().join("identity").to_str().unwrap().to_owned()
            } else {
                String::new()
            },
        };
        let login = p.clone();
        let mut fingerprint = None;
        let handle = if mode == "ftp" {
            tokio::task::spawn_blocking(move || ui.done(files::ftp(p, "fixture".into(), rx, &ui)))
        } else if mode == "reconnect" {
            let (p, secret): (Profile, String) =
                verified_login.take().context("missing saved login")?;
            let known = p.login_pin.clone();
            assert!(known.is_some());
            tokio::spawn(async move { ui.done(ssh::run(p, secret, known, rx, &ui).await) })
        } else {
            let known = (mode == "changed").then(|| "SHA256:wrong".into());
            let secret = if mode == "key" {
                "local-test"
            } else {
                "fixture"
            };
            tokio::spawn(
                async move { ui.done(ssh::run(p, secret.to_owned(), known, rx, &ui).await) },
            )
        };
        let name = format!("测试 {mode}.bin");
        let remote = format!("/{name}");
        let dest = local.path().join(mode);
        let (mut echo, mut stats, mut copied, mut duplicate) =
            (mode == "ftp", mode == "ftp", false, false);
        let mut inventory_count = if mode == "ftp" { 3 } else { 0 };
        let mut trusted = false;
        while !echo || !stats || !copied || !duplicate || inventory_count < 3 {
            match tokio::time::timeout(Duration::from_secs(8), replies.recv())
                .await?
                .context("channel ended")?
            {
                Message::Processes(_, snapshot) => {
                    let first = snapshot.view(&Default::default());
                    assert_eq!(first["rows"][0]["pid"], 77);
                    assert_eq!(first["total"], 16001);
                    assert_eq!(first["rows"].as_array().unwrap().len(), 30);
                    let query = serde_json::from_value(
                        json!({"sort":"pid","ascending":true,"needle":"worker-16999","page":0}),
                    )?;
                    assert_eq!(snapshot.view(&query)["rows"][0]["pid"], 16999);
                    inventory_count += 1;
                }
                Message::Trust(_, fp, reply) => {
                    assert!(fp.starts_with("SHA256:"));
                    assert_ne!(mode, "reconnect");
                    fingerprint = Some(fp);
                    trusted = true;
                    let _ = reply.send(true);
                }
                Message::Reply(_, v) => match v["type"].as_str().unwrap() {
                    "connected" => {
                        assert!(mode == "ftp" || mode == "reconnect" || trusted);
                        if mode == "ssh" {
                            verified_login = Some(credentials::tests::saved_login(
                                login.clone(),
                                fingerprint.take().unwrap(),
                                "fixture",
                            )?);
                        }
                        if mode != "ftp" {
                            let (result, check) = oneshot::channel();
                            tx.send(Command::Check(agent::Check::Kernel, result))
                                .unwrap();
                            let sample =
                                tokio::time::timeout(Duration::from_secs(10), check).await???;
                            assert_eq!(sample["output"], "Linux 6.8-test\n");
                            assert_eq!(sample["exit"], 0);
                            use inventory::Panel;
                            for panel in [Panel::Mounts, Panel::Docker, Panel::Processes] {
                                tx.send(Command::Inspect(panel)).unwrap();
                            }
                            tx.send(Command::Input("Portlight\r".into())).unwrap();
                        }
                        tx.send(Command::Files(Job::Upload(remote.clone(), source.clone())))
                            .unwrap();
                    }
                    "inventory" => {
                        let data = &v["data"]["rows"][0];
                        match v["panel"].as_str().unwrap() {
                            "mounts" => assert_eq!(data["path"], "/"),
                            "docker" => assert_eq!(data["name"], "api"),
                            _ => panic!("Unknown panel"),
                        }
                        inventory_count += 1;
                    }
                    "stats" => {
                        assert_eq!(v["data"]["mem"], 80);
                        assert_eq!(v["data"]["cores"], json!({"0":null,"1":null}));
                        stats = true;
                    }
                    "output" => {
                        let b = STANDARD.decode(v["bytes"].as_str().unwrap())?;
                        echo |= String::from_utf8_lossy(&b).contains("echoed.Portlight");
                    }
                    "transferred" if !dest.exists() => {
                        tx.send(Command::Files(Job::List(".".into()))).unwrap();
                    }
                    "listing" => {
                        assert!(
                            v["entries"]
                                .as_array()
                                .unwrap()
                                .iter()
                                .any(|x| x["name"] == name)
                        );
                        tx.send(Command::Files(Job::Download(remote.clone(), dest.clone())))
                            .unwrap();
                    }
                    "transferred" => {
                        assert_eq!(std::fs::read(&dest)?, data);
                        copied = true;
                        tx.send(Command::Files(Job::Upload(remote.clone(), source.clone())))
                            .unwrap();
                    }
                    "fileError" if copied => {
                        duplicate = true;
                    }
                    "closed" if mode == "changed" => {
                        assert!(v["error"].as_str().unwrap().contains("指纹"), "{v}");
                        break;
                    }
                    "progress" => {}
                    _ => panic!("{mode} {v}"),
                },
                Message::Agent(_) | Message::Request(_) => unreachable!(),
            }
        }
        drop(tx);
        handle.await?;
    }
    drop(server.0.stdin.take());
    assert!(server.0.wait()?.success());
    Ok(())
}
