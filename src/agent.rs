use super::{
    Command, Message, Session, config_file,
    model::{Model, PROMPT, Settings, scrub},
};
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    time::Duration,
};
use tao::event_loop::EventLoopProxy;
use tokio::{
    runtime::Runtime,
    sync::{mpsc, oneshot},
    task::{JoinHandle, JoinSet},
    time::timeout,
};

const PROTOCOL: &str = include_str!("tool_protocol.md");

type Sessions = BTreeMap<u64, Session>;
type Dispatch = std::sync::Arc<dyn Fn(Event) + Send + Sync>;
#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "camelCase")]
pub enum Action {
    Settings,
    SavePrompt {
        prompt: String,
    },
    Save {
        config: Settings,
        key: String,
        clear: bool,
    },
    Test,
    Read {
        ids: Vec<u64>,
    },
    Note {
        id: u64,
        text: String,
    },
    Clear {
        ids: Vec<u64>,
    },
    Send {
        ids: Vec<u64>,
        text: String,
    },
    Cancel {
        run: u64,
    },
    Approve {
        run: u64,
    },
}
pub enum Event {
    Review(u64, Value, oneshot::Sender<()>),
    Done(u64, Result<String>),
    Tested(Result<()>),
}
#[derive(Clone, Serialize, Deserialize)]
struct Turn {
    question: String,
    answer: String,
}
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Store {
    #[serde(skip)]
    english: bool,
    prompt: Option<String>,
    config: Settings,
    notes: BTreeMap<String, String>,
    threads: BTreeMap<String, Vec<Turn>>,
}
struct Target {
    id: u64,
    identity: String,
    label: String,
    stats: Value,
    sender: mpsc::UnboundedSender<Command>,
}
impl Target {
    fn select(mut ids: Vec<u64>, sessions: &Sessions) -> Result<Vec<Self>> {
        ensure!(
            (1..=12).contains(&ids.len()),
            "请选择 1 到 12 台 SSH 服务器"
        );
        ids.sort_unstable();
        ids.dedup();
        ids.into_iter()
            .map(|id| {
                let s = sessions.get(&id).context("所选服务器已断开，请重新选择")?;
                ensure!(
                    s.online && s.profile.protocol == "ssh",
                    "仅支持在线 SSH 会话"
                );
                let p = &s.profile;
                let stats = s
                    .stats
                    .as_ref()
                    .filter(|(t, _)| t.elapsed() < Duration::from_secs(15))
                    .map(|(t, d)| json!({"ageSeconds":t.elapsed().as_secs(),"sample":d}))
                    .unwrap_or_default();
                Ok(Self {
                    id,
                    identity: s.identity.clone(),
                    label: format!("{} ({}@{}:{})", p.name, p.user, p.host, p.port),
                    stats,
                    sender: s.sender.clone(),
                })
            })
            .collect()
    }
}
fn scope(targets: &[Target]) -> String {
    let mut keys = targets
        .iter()
        .map(|t| t.identity.as_str())
        .collect::<Vec<_>>();
    keys.sort_unstable();
    serde_json::to_string(&keys).unwrap()
}
impl Store {
    fn default_prompt(&self) -> &'static str {
        if self.english {
            include_str!("system_prompt_en.md")
        } else {
            PROMPT
        }
    }
    fn protocol(&self) -> &'static str {
        if self.english {
            include_str!("tool_protocol_en.md")
        } else {
            PROTOCOL
        }
    }
    fn prompt(&self) -> &str {
        self.prompt
            .as_deref()
            .unwrap_or(self.default_prompt())
            .trim()
    }
    fn save_prompt(&mut self, value: String, path: &std::path::Path) -> Result<()> {
        let value = value.trim();
        ensure!(
            !value.is_empty() && value.chars().count() <= 16000,
            "操作规范应为 1 至 16,000 个字符"
        );
        let custom = (value != self.default_prompt().trim()).then(|| value.to_owned());
        let previous = std::mem::replace(&mut self.prompt, custom);
        if let Err(error) = self.persist_to(path) {
            self.prompt = previous;
            return Err(error);
        }
        Ok(())
    }

    fn history(&self, key: &str) -> &[Turn] {
        self.threads.get(key).map(Vec::as_slice).unwrap_or_default()
    }
    fn recent(&self, key: &str, mut budget: usize) -> Vec<Value> {
        let mut turns = Vec::new();
        for turn in self.history(key).iter().rev().take(10) {
            if budget == 0 {
                break;
            }
            let q = turn
                .question
                .chars()
                .take(budget.min(1200))
                .collect::<String>();
            budget -= q.chars().count();
            let a = turn
                .answer
                .chars()
                .take(budget.min(3000))
                .collect::<String>();
            budget -= a.chars().count();
            turns.push(json!({"question":q,"answer":a}));
        }
        turns.reverse();
        turns
    }
    fn messages(&self, targets: &[Target], question: &str) -> Vec<Value> {
        let servers = targets
            .iter()
            .map(|t| {
                // A joint conversation can read the selected single-host histories, never the inverse.
                let key = scope(std::slice::from_ref(t));
                json!({"id":t.id,"name":scrub(&t.label),"notes":self.notes.get(&t.identity),
                "metrics":t.stats,"history":self.recent(&key,12000/targets.len())})
            })
            .collect::<Vec<_>>();
        let joint = if targets.len() > 1 {
            self.recent(&scope(targets), 7000)
        } else {
            vec![]
        };
        let body = json!({"servers":servers,"jointHistory":joint,"question":question});
        vec![
            json!({"role":"system","content":format!("{}\n\n{}",self.prompt(),self.protocol())}),
            json!({"role":"user","content":body.to_string()}),
        ]
    }
    fn persist(&self) -> Result<()> {
        let path = config_file()?.with_file_name("agent.json");
        self.persist_to(&path)
    }
    fn persist_to(&self, path: &std::path::Path) -> Result<()> {
        let dir = path.parent().unwrap();
        std::fs::create_dir_all(dir)?;
        let mut file = tempfile::NamedTempFile::new_in(dir)?;
        if self.config.persist {
            serde_json::to_writer(&mut file, self)?;
        } else {
            serde_json::to_writer(
                &mut file,
                &json!({"config":self.config,"notes":self.notes,"prompt":self.prompt}),
            )?;
        }
        file.persist(path)?;
        Ok(())
    }
}
struct Job {
    ids: Vec<u64>,
    scope: String,
    question: String,
    review: Value,
    approve: Option<oneshot::Sender<()>>,
    task: JoinHandle<()>,
}
impl Drop for Job {
    fn drop(&mut self) {
        self.task.abort();
    }
}
#[derive(Default)]
pub struct Agent {
    store: Store,
    key: String,
    serial: u64,
    jobs: BTreeMap<u64, Job>,
}
impl Agent {
    pub fn load() -> Result<Self> {
        let path = config_file()?.with_file_name("agent.json");
        let mut agent = Self::default();
        if path.try_exists()? {
            agent.store = serde_json::from_slice(&std::fs::read(path)?)?;
        }
        Ok(agent)
    }
    pub fn language(&mut self, english: bool) {
        self.store.english = english;
    }
    pub fn disconnect(&mut self, id: u64) {
        self.jobs.retain(|_, j| !j.ids.contains(&id));
    }
    fn settings(&self, saved: bool) -> Value {
        json!({"type":"settings","config":self.store.config,"hasKey":!self.key.is_empty()||self.store.config.remember,"prompt":self.store.prompt(),"defaultPrompt":self.store.default_prompt().trim(),"protocol":self.store.protocol(),"saved":saved})
    }
    fn view(&self, targets: &[Target]) -> Value {
        let key = scope(targets);
        let job = self
            .jobs
            .iter()
            .find(|(_, j)| j.scope == key)
            .map(|(id, j)| {
                json!({
                    "run":id,"question":j.question,"review":j.review
                })
            });
        json!({"type":"chat","ids":targets.iter().map(|t|t.id).collect::<Vec<_>>(),
            "turns":self.store.history(&key),"job":job,
            "notes":targets.iter().map(|t|json!({"id":t.id,"name":t.label,"text":self.store.notes.get(&t.identity)})).collect::<Vec<_>>()})
    }
    pub fn handle(
        &mut self,
        action: Action,
        sessions: &Sessions,
        proxy: &EventLoopProxy<Message>,
        runtime: &Runtime,
    ) -> Result<Value> {
        let _runtime_context = runtime.enter();
        let proxy = proxy.clone();
        let emit: Dispatch = std::sync::Arc::new(move |ev| {
            let _ = proxy.send_event(Message::Agent(ev));
        });
        match action {
            Action::Settings => Ok(self.settings(false)),
            Action::SavePrompt { prompt } => {
                self.store
                    .save_prompt(prompt, &config_file()?.with_file_name("agent.json"))?;
                Ok(json!({"type":"promptSaved","prompt":self.store.prompt()}))
            }
            Action::Save {
                mut config,
                key,
                clear,
            } => {
                ensure!(self.jobs.is_empty(), "请先结束进行中的 AI 请求，再修改模型");
                config.normalize()?;
                let previous = &self.store.config;
                let next = config.update_key(previous, &self.key, key, clear)?;
                self.key = next;
                self.store.config = config;
                self.store.persist()?;
                Ok(self.settings(true))
            }
            Action::Test => {
                let model = Model::new(self.store.config.clone(), &self.key)?;
                runtime.spawn(async move {
                    let res = model
                        .complete(&[json!({"role":"user","content":"Reply OK."})])
                        .await
                        .map(|_| ());
                    emit(Event::Tested(res));
                });
                Ok(json!({"type":"testing"}))
            }
            Action::Note { id, text } => {
                let targets = Target::select(vec![id], sessions)?;
                ensure!(text.chars().count() <= 1600, "备注不能超过 1600 字");
                self.store
                    .notes
                    .insert(targets[0].identity.clone(), scrub(text.trim()));
                self.store.persist()?;
                Ok(json!({"type":"noteSaved","id":id}))
            }
            Action::Read { ids } => Ok(self.view(&Target::select(ids, sessions)?)),
            Action::Clear { ids } => {
                let targets = Target::select(ids, sessions)?;
                let key = scope(&targets);
                ensure!(
                    !self.jobs.values().any(|j| j.scope == key),
                    "请先停止当前请求"
                );
                self.store.threads.remove(&key);
                self.store.persist()?;
                Ok(self.view(&targets))
            }
            Action::Cancel { run } => {
                let job = self.jobs.remove(&run).context("请求已结束")?;
                Ok(json!({"type":"chatChanged","ids":job.ids}))
            }
            Action::Approve { run } => {
                let job = self.jobs.get_mut(&run).context("请求已过期")?;
                Target::select(job.ids.clone(), sessions)?;
                job.approve
                    .take()
                    .context("没有待批准的检查")?
                    .send(())
                    .map_err(|_| anyhow::anyhow!("检查已过期"))?;
                job.review = json!({"running":true});
                Ok(json!({"type":"chatChanged","ids":job.ids}))
            }
            Action::Send { ids, text } => {
                let targets = Target::select(ids, sessions)?;
                let question = scrub(text.trim());
                ensure!(
                    !question.is_empty() && question.chars().count() <= 6000,
                    "问题长度应在 1 至 6000 字之间"
                );
                let key = scope(&targets);
                ensure!(
                    !self.jobs.values().any(|j| j.scope == key),
                    "该对话已有请求进行中"
                );
                let model = Model::new(self.store.config.clone(), &self.key)?;
                let english = self.store.english;
                let messages = self.store.messages(&targets, &question);
                self.serial += 1;
                let run = self.serial;
                let ids = targets.iter().map(|t| t.id).collect::<Vec<_>>();
                let task = runtime.spawn(async move {
                    let result = coordinate(&model, messages, targets, run, &emit, english).await;
                    emit(Event::Done(run, result));
                });
                self.jobs.insert(
                    run,
                    Job {
                        ids: ids.clone(),
                        scope: key,
                        question,
                        review: Value::Null,
                        approve: None,
                        task,
                    },
                );
                Ok(json!({"type":"chatChanged","ids":ids,"started":true}))
            }
        }
    }
    pub fn event(&mut self, event: Event) -> Result<Value> {
        match event {
            Event::Tested(result) => {
                Ok(json!({"type":"tested","error":result.err().map(|e|format!("{e:#}"))}))
            }
            Event::Review(run, review, sender) => {
                let Some(job) = self.jobs.get_mut(&run) else {
                    return Ok(Value::Null);
                };
                job.review = review;
                job.approve = Some(sender);
                Ok(json!({"type":"chatChanged","ids":job.ids,"review":true}))
            }
            Event::Done(run, result) => {
                let Some(job) = self.jobs.remove(&run) else {
                    return Ok(Value::Null);
                };
                if let Err(e) = result {
                    return Ok(
                        json!({"type":"chatChanged","ids":job.ids,"error":format!("{e:#}"),"retry":job.question}),
                    );
                }
                let log = self.store.threads.entry(job.scope.clone()).or_default();
                log.push(Turn {
                    question: job.question.clone(),
                    answer: scrub(&result?),
                });
                if log.len() > 30 {
                    log.remove(0);
                }
                let warning = if self.store.config.persist {
                    self.store
                        .persist()
                        .err()
                        .map(|e| format!("对话仅保留在内存：{e}"))
                } else {
                    None
                };
                Ok(json!({"type":"chatChanged","ids":job.ids,"warning":warning,"finished":true}))
            }
        }
    }
}

#[derive(Deserialize, Clone, Copy, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum Check {
    Uptime,
    Memory,
    Disk,
    Inodes,
    Kernel,
    Cpu,
}
impl Check {
    pub fn command(self) -> &'static str {
        match self {
            Self::Uptime => "uptime",
            Self::Memory => "free -m",
            Self::Disk => "df -Pk /",
            Self::Inodes => "df -Pi /",
            Self::Kernel => "uname -sr",
            Self::Cpu => "getconf _NPROCESSORS_ONLN",
        }
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Plan {
    target: u64,
    kind: Check,
    reason: String,
}
#[derive(Deserialize)]
struct Reply {
    answer: String,
    #[serde(default)]
    checks: Vec<Plan>,
}
fn parse(text: &str, targets: &[Target]) -> Result<Reply> {
    let raw = text
        .strip_prefix("```json")
        .or_else(|| text.strip_prefix("```"))
        .unwrap_or(text)
        .trim()
        .trim_end_matches("```")
        .trim();
    let mut response = if raw.starts_with('{') {
        serde_json::from_str::<Reply>(raw)
            .context("模型返回了不支持的操作或格式，未执行任何检查")?
    } else {
        Reply {
            answer: text.to_owned(),
            checks: vec![],
        }
    };
    ensure!(response.checks.len() <= 12, "检查项超过上限");
    let mut seen = BTreeSet::new();
    response.checks.retain(|p| seen.insert((p.target, p.kind)));
    for p in &response.checks {
        ensure!(
            targets.iter().any(|t| t.id == p.target),
            "模型引用了未选中的主机，已阻止执行"
        );
        ensure!(p.reason.len() <= 1000, "检查说明过长");
    }
    Ok(response)
}

async fn coordinate(
    model: &Model,
    mut messages: Vec<Value>,
    targets: Vec<Target>,
    run: u64,
    emit: &Dispatch,
    english: bool,
) -> Result<String> {
    let text = model.complete(&messages).await?;
    let reply = parse(&text, &targets)?;
    if reply.checks.is_empty() {
        return Ok(reply.answer);
    }
    let checks = reply
        .checks
        .iter()
        .map(|p| {
            let t = targets.iter().find(|t| t.id == p.target).unwrap();
            json!({"id":t.id,"host":t.label,"command":p.kind.command(),"reason":scrub(&p.reason)})
        })
        .collect::<Vec<_>>();
    let (approve, wait) = oneshot::channel();
    emit(Event::Review(
        run,
        json!({"answer":scrub(&reply.answer),"checks":checks}),
        approve,
    ));
    timeout(Duration::from_secs(300), wait)
        .await
        .context("确认已超时，未发起检查")??;
    let mut tasks = JoinSet::new();
    for p in reply.checks {
        let sender = targets
            .iter()
            .find(|t| t.id == p.target)
            .unwrap()
            .sender
            .clone();
        tasks.spawn(async move {
            let (tx, rx) = oneshot::channel();
            let res = if sender.send(Command::Check(p.kind, tx)).is_err() {
                Err(anyhow::anyhow!("会话已关闭"))
            } else {
                match timeout(Duration::from_secs(55), rx).await {
                    Ok(Ok(res)) => res,
                    _ => Err(anyhow::anyhow!("检查未完成")),
                }
            };
            json!({"target":p.target,"kind":p.kind,"result":res.unwrap_or_else(|e|json!({"error":e.to_string()}))})
        });
    }
    let mut results = Vec::new();
    while let Some(result) = tasks.join_next().await {
        results.push(result?);
    }
    messages.push(json!({"role":"assistant","content":text}));
    let request = if english {
        "Give a final answer based on these read-only results. Do not request further checks."
    } else {
        "基于这些只读结果给出最终回答，不再申请检查。"
    };
    messages.push(
        json!({"role":"user","content":json!({"results":results,"request":request}).to_string()}),
    );
    let final_text = model.complete(&messages).await?;
    let final_reply = parse(&final_text, &targets)?;
    if !final_reply.checks.is_empty() {
        bail!("本轮已检查一次，未执行模型追加的检查")
    }
    let audit = checks
        .iter()
        .map(|p| {
            format!(
                "{}  ·  {}",
                p["host"].as_str().unwrap(),
                p["command"].as_str().unwrap()
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    let heading = if english {
        "Submitted read-only checks"
    } else {
        "已提交的只读检查"
    };
    Ok(format!("{}\n\n{heading}\n{audit}", final_reply.answer))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn target(id: u64) -> (Target, mpsc::UnboundedReceiver<Command>) {
        let (sender, rx) = mpsc::unbounded_channel();
        (
            Target {
                id,
                label: format!("node-{id}"),
                identity: format!("identity-{id}"),
                stats: json!({"cpu":id}),
                sender,
            },
            rx,
        )
    }
    #[test]
    fn prompt_without_history_round_trip() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("agent.json");
        let mut store: Store = serde_json::from_str(r#"{"notes":{}}"#)?;
        assert_eq!(store.prompt(), PROMPT.trim());
        store.threads.insert("unused".into(), Vec::new());
        store.save_prompt("只用中文".into(), &path)?;
        let mut store: Store = serde_json::from_slice(&std::fs::read(&path)?)?;
        assert!(store.threads.is_empty());
        assert_eq!(
            store.messages(&[], "test")[0]["content"],
            format!("只用中文\n\n{PROTOCOL}")
        );
        assert!(store.save_prompt("  ".into(), &path).is_err());
        assert!(store.save_prompt("A".repeat(16001), &path).is_err());
        assert!(
            store
                .save_prompt("invalid path".into(), dir.path())
                .is_err()
        );
        assert_eq!(store.prompt(), "只用中文");
        store.config.persist = true;
        store.save_prompt(PROMPT.into(), &path)?;
        let store: Store = serde_json::from_slice(&std::fs::read(&path)?)?;
        assert!(store.prompt.is_none());
        assert_eq!(store.prompt(), PROMPT.trim());
        Ok(())
    }
    #[test]
    fn language_switch_preserves_custom_rules() {
        let mut store = Store {
            english: true,
            ..Default::default()
        };
        assert!(store.prompt().contains("English"));
        assert!(
            store.messages(&[], "test")[0]["content"]
                .as_str()
                .unwrap()
                .contains("Tool protocol")
        );
        store.prompt = Some("我的规则".into());
        store.english = false;
        assert_eq!(store.prompt(), "我的规则");
        store.english = true;
        assert_eq!(store.prompt(), "我的规则");
    }
    #[test]
    fn private_and_group_contexts() {
        let mut store = Store::default();
        let mut targets = vec![target(1).0, target(2).0, target(3).0];
        for t in &targets {
            store
                .notes
                .insert(t.identity.clone(), format!("note-{}", t.id));
            store.threads.insert(
                scope(std::slice::from_ref(t)),
                vec![Turn {
                    question: "?".into(),
                    answer: format!("answer-{}", t.id),
                }],
            );
        }
        store.threads.insert(
            scope(&targets[..2]),
            vec![Turn {
                question: "?".into(),
                answer: "joint-answer".into(),
            }],
        );
        targets.swap(0, 1);
        let both = store.messages(&targets[..2], "compare")[1]["content"].to_string();
        for yes in ["note-1", "answer-1", "note-2", "answer-2", "joint-answer"] {
            assert!(both.contains(yes))
        }
        for no in ["note-3", "answer-3", "node-3"] {
            assert!(!both.contains(no))
        }
        let single = store.messages(&targets[..1], "single")[1]["content"].to_string();
        assert!(single.contains("answer-2"));
        for no in ["note-1", "answer-1", "node-3", "joint-answer"] {
            assert!(!single.contains(no))
        }
        targets[0].id = 77;
        assert!(
            store.messages(&targets[..1], "reconnected")[1]["content"]
                .to_string()
                .contains("answer-2")
        );
    }
    #[test]
    fn rejects_unselected_or_arbitrary_checks() {
        let nodes = [target(1).0];
        for check in [
            json!({"target":2,"kind":"memory","reason":"not selected"}),
            json!({"target":1,"kind":"shell","reason":"unsupported"}),
            json!({"target":1,"kind":"cpu","reason":"unexpected field","command":"echo hi"}),
        ] {
            assert!(
                parse(
                    &json!({"answer":"test","checks":[check]}).to_string(),
                    &nodes
                )
                .is_err()
            );
        }
        assert!(parse("plain text", &nodes).unwrap().checks.is_empty());
    }
    #[tokio::test]
    #[ignore = "starts a loopback Chat Completions test server"]
    async fn model_approval_and_routing() -> Result<()> {
        use tokio::{
            io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
            net::TcpListener,
        };
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let settings = Settings {
            endpoint: format!("http://{}/v1", listener.local_addr()?),
            model: "test-model".into(),
            ..Default::default()
        };
        let fixture = tokio::spawn(async move {
            for pass in 0..2 {
                let (socket, _) = listener.accept().await.unwrap();
                let mut socket = BufReader::new(socket);
                let mut line = String::new();
                socket.read_line(&mut line).await.unwrap();
                assert_eq!(line, "POST /v1/chat/completions HTTP/1.1\r\n");
                let mut n = 0;
                let mut authorized = false;
                loop {
                    line.clear();
                    socket.read_line(&mut line).await.unwrap();
                    if line == "\r\n" || line.is_empty() {
                        break;
                    }
                    if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                        n = value.trim().parse::<usize>().unwrap()
                    }
                    authorized |= line
                        .to_ascii_lowercase()
                        .contains("authorization: bearer test-only");
                }
                assert!(authorized);
                let mut buf = vec![0; n];
                socket.read_exact(&mut buf).await.unwrap();
                let body: Value = serde_json::from_slice(&buf).unwrap();
                assert_eq!(body["model"], "test-model");
                assert_eq!(
                    body["messages"][0]["content"],
                    format!("检查时使用中文\n\n{PROTOCOL}")
                );
                assert!(!body.to_string().contains("test-only"));
                let answer = if pass == 0 {
                    json!({"answer":"核实内核","checks":[{"target":2,"kind":"kernel","reason":"核实版本"}]})
                } else {
                    assert!(
                        body["messages"][3]["content"]
                            .as_str()
                            .unwrap()
                            .contains("Linux 6.8-test")
                    );
                    json!({"answer":"核实完成","checks":[]})
                };
                let data =
                    json!({"choices":[{"message":{"content":answer.to_string()}}]}).to_string();
                socket.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{data}",data.len()).as_bytes()).await.unwrap();
            }
        });
        let (a, mut first) = target(1);
        let (b, mut second) = target(2);
        let nodes = vec![a, b];
        let messages = Store {
            prompt: Some("检查时使用中文".into()),
            ..Default::default()
        }
        .messages(&nodes, "请核实第二台的内核");
        let (events, mut rx) = mpsc::unbounded_channel();
        let emit: Dispatch = std::sync::Arc::new(move |e| {
            let _ = events.send(e);
        });
        let model = Model::new(settings, "test-only")?;
        let result =
            tokio::spawn(async move { coordinate(&model, messages, nodes, 7, &emit, false).await });
        let Some(Event::Review(7, review, approve)) =
            timeout(Duration::from_secs(6), rx.recv()).await?
        else {
            bail!("expected review: {:?}", result.await?)
        };
        assert_eq!(review["checks"][0]["command"], "uname -sr");
        assert!(first.try_recv().is_err() && second.try_recv().is_err());
        approve.send(()).unwrap();
        let Some(Command::Check(Check::Kernel, reply)) =
            timeout(Duration::from_secs(5), second.recv()).await?
        else {
            bail!("wrong check")
        };
        reply
            .send(Ok(json!({"exit":0,"output":"Linux 6.8-test"})))
            .unwrap();
        assert!(
            timeout(Duration::from_secs(6), result)
                .await???
                .contains("核实完成")
        );
        assert!(first.try_recv().is_err());
        fixture.await?;
        Ok(())
    }
}
