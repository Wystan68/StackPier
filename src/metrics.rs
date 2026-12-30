use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::{collections::BTreeMap, time::Instant};

// One non-interactive SSH channel per sample. Read counters without installing any agent.
pub const COMMAND: &str = r#"export LC_ALL=C
test -r /proc/stat && test -r /proc/meminfo || exit 1
echo PORTLIGHT_BEGIN
awk '/^cpu[0-9]*[[:space:]]/ {print $1,$2,$3,$4,$5,$6,$7,$8,$9}' /proc/stat
awk '/^MemTotal:/{t=$2} /^MemAvailable:/{a=$2} END { print t,a }' /proc/meminfo
df -Pk / | awk 'END {print $2,$3}'
awk -F '[: ]+' 'NR>2 && $0 !~ /^[ ]*lo:/ {
  sub(/^ +/,""); rx+=$2; tx+=$10
  records=records sprintf("\t%s %s %s",$1,$2,$10)
} END {printf "%.0f %.0f%s\n",rx,tx,records}' /proc/net/dev
cut -d' ' -f1 /proc/uptime
cut -d' ' -f1-3 /proc/loadavg
uname -snr
"#;

#[derive(Default)]
pub struct Sampler {
    last: Option<(Instant, u64, u64, u64, u64)>,
    counters: BTreeMap<String, (u64, u64)>,
    cores: BTreeMap<u32, (u64, u64)>,
}
fn rates(previous: (u64, u64), next: (u64, u64), dt: f64) -> Option<(f64, f64)> {
    if dt <= 0. {
        return None;
    }
    Some((
        next.0.checked_sub(previous.0)? as f64 / dt,
        next.1.checked_sub(previous.1)? as f64 / dt,
    ))
}

fn cpu_times(line: &str) -> Result<(u64, u64)> {
    // Guest time is already included in user/nice. Ignore fields after steal.
    let ticks = line
        .split_whitespace()
        .skip(1)
        .take(8)
        .map(str::parse::<u64>)
        .collect::<Result<Vec<_>, _>>()?;
    ensure!(ticks.len() == 8, "CPU 数据不完整");
    let total = ticks
        .iter()
        .try_fold(0u64, |sum, n| sum.checked_add(*n))
        .context("CPU 数据异常")?;
    Ok((total, ticks[3] + ticks[4]))
}
fn utilization(previous: (u64, u64), current: (u64, u64)) -> Option<f64> {
    let total = current.0.checked_sub(previous.0)?;
    let idle = current.1.checked_sub(previous.1)?;
    if total == 0 || idle > total {
        return None;
    }
    Some(100. * (total - idle) as f64 / total as f64)
}
impl Sampler {
    pub fn sample(&mut self, raw: &str, now: Instant) -> Result<Value> {
        let mut lines = raw
            .split_once("PORTLIGHT_BEGIN\n")
            .context("监控需要 Linux /proc")?
            .1
            .lines()
            .peekable();
        let global = lines.next().context("缺少 CPU 数据")?;
        ensure!(
            global.split_whitespace().next() == Some("cpu"),
            "CPU 数据异常"
        );
        let (total, idle) = cpu_times(global)?;
        let mut next = BTreeMap::new();
        let mut cores = BTreeMap::new();
        while let Some(line) = lines.next_if(|line| line.starts_with("cpu")) {
            let id = line.split_whitespace().next().context("CPU 编号缺失")?[3..].parse::<u32>()?;
            let ticks = cpu_times(line)?;
            cores.insert(
                id,
                self.cores.get(&id).and_then(|&old| utilization(old, ticks)),
            );
            next.insert(id, ticks);
        }
        let mut numbers = |n: usize| -> Result<Vec<u64>> {
            let line = lines.next().context("缺少监控数据")?;
            let values = line
                .split_whitespace()
                .take(n)
                .map(str::parse::<u64>)
                .collect::<Result<Vec<_>, _>>()?;
            ensure!(values.len() == n, "监控数据不完整");
            Ok(values)
        };
        let mem = numbers(2)?;
        let disk = numbers(2)?;
        let mut parts = lines.next().context("缺少网络数据")?.split('\t');
        let mut total_bytes = parts.next().unwrap_or_default().split_whitespace();
        let net = (
            total_bytes.next().context("缺少接收数据")?.parse()?,
            total_bytes.next().context("缺少发送数据")?.parse()?,
        );
        let counters = parts
            .filter_map(|row| {
                let mut fields = row.split_whitespace();
                Some((
                    fields.next()?.to_owned(),
                    (
                        fields.next()?.parse::<u64>().ok()?,
                        fields.next()?.parse::<u64>().ok()?,
                    ),
                ))
            })
            .collect::<BTreeMap<_, _>>();
        let dt = self
            .last
            .map(|(last, ..)| now.duration_since(last).as_secs_f64())
            .unwrap_or_default();
        let mut combined = None;
        let mut interfaces = Vec::new();
        for (name, &bytes) in &counters {
            let flow = self
                .counters
                .get(name)
                .and_then(|&old| rates(old, bytes, dt));
            if let Some((down, up)) = flow {
                let sum = combined.get_or_insert((0., 0.));
                sum.0 += down;
                sum.1 += up;
            }
            interfaces.push(json!({"name":name,"rx":flow.map(|v|v.0),"tx":flow.map(|v|v.1),"received":bytes.0,"sent":bytes.1}));
        }
        ensure!(mem[0] > 0 && disk[0] > 0, "容量数据异常");
        let uptime = lines
            .next()
            .context("uptime")?
            .split('.')
            .next()
            .unwrap_or_default()
            .parse::<u64>()?;
        let load = lines.next().context("load")?;
        let system = lines.next().context("uname")?;
        let (mut cpu, mut rx, mut tx) = (None, None, None);
        if let Some((_, t, i, r, s)) = self.last {
            cpu = utilization((t, i), (total, idle));
            // New or removed virtual interfaces must not create a traffic spike.
            if counters.is_empty() && self.counters.is_empty() {
                combined = rates((r, s), net, dt);
            }
            if let Some((down, up)) = combined {
                rx = Some(down);
                tx = Some(up);
            }
        }
        self.last = Some((now, total, idle, net.0, net.1));
        self.counters = counters;
        self.cores = next;
        Ok(
            json!({"cpu":cpu,"cores":cores,"mem":mem[0].saturating_sub(mem[1]),"memTotal":mem[0],
            "disk":disk[1],"diskTotal":disk[0],"rx":rx,"tx":tx,
            "interfaces":interfaces,"load":load,"uptime":uptime,"system":system}),
        )
    }
}

#[test]
fn linux_deltas() {
    let mut sampler = Sampler::default();
    let t = Instant::now();
    let data = "PORTLIGHT_BEGIN\ncpu 10 0 10 80 0 0 0 0 9 0\n1000 400\n500 250\n120 80\n123.12\n0.21 0.25 0.41\nLinux test 6";
    let first = sampler.sample(data, t).unwrap();
    assert!(first["cpu"].is_null());
    assert_eq!(first["mem"], 600);
    let next = sampler
        .sample(
            &data
                .replace("10 0 10 80", "15 0 10 95")
                .replace("120 80", "320 180"),
            t + std::time::Duration::from_secs(2),
        )
        .unwrap();
    assert_eq!(next["cpu"], 25.);
    assert_eq!(next["rx"], 100.);
    assert_eq!(next["tx"], 50.);
    assert!(sampler.sample("unsupported", t).is_err());
}

#[test]
fn collect_linux_fixture() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path().join("proc");
    std::fs::create_dir_all(root.join("net"))?;
    for (path, body) in [
        (
            "stat",
            "cpu  400 1 20 100 7 0 9 0 0 0\ncpu0 100 1 10 50 3 0 4 0 0 0\ncpu3 300 0 10 50 4 0 5 0 0 0\nintr 100\n",
        ),
        (
            "meminfo",
            "MemTotal:       16200000 kB\nMemAvailable:   4200000 kB\n",
        ),
        ("uptime", "709.02 100.12\n"),
        ("loadavg", "0.10 0.20 0.30 1/123 500\n"),
        (
            "net/dev",
            "Inter-| Receive | Transmit\n face |bytes |bytes\n  lo: 500 0 0 0 0 0 0 0 800 0 0 0 0 0 0 0\n eth0: 1234 1 2 3 4 5 6 7 2000 1 2 3 4 5 6 7\n  enp3s0: 6 1 2 3 4 5 6 7 10 1 2 3 4 5 6 7\n",
        ),
    ] {
        std::fs::write(root.join(path), body)?;
    }
    let out = std::process::Command::new("/bin/sh")
        .current_dir(tmp.path())
        .arg("-c")
        .arg(COMMAND.replace("/proc/", "./proc/"))
        .output()?;
    let mut sampler = Sampler::default();
    let sample = sampler.sample(&String::from_utf8(out.stdout)?, Instant::now())?;
    assert_eq!(sample["mem"], 12000000);
    assert_eq!(sample["cores"], json!({"0":null,"3":null}));
    assert_eq!(sample["uptime"], 709);
    assert_eq!(sample["load"], "0.10 0.20 0.30");
    let (_, _, _, rx, tx) = sampler.last.unwrap();
    assert_eq!((rx, tx), (1240, 2010));
    assert_eq!(sample["interfaces"].as_array().unwrap().len(), 2);
    assert_eq!(sample["interfaces"][1]["name"], "eth0");
    Ok(())
}

#[test]
fn per_interface_rates_ignore_added_and_reset_devices() {
    let mut sampler = Sampler::default();
    let start = Instant::now();
    let row = |devices: &str| {
        format!(
            "PORTLIGHT_BEGIN\ncpu 10 0 10 80 0 0 0 0\n1000 400\n500 250\n{devices}\n123.12\n0.21 0.25 0.41\nLinux test 6"
        )
    };
    let first = sampler
        .sample(&row("1000 100\teth0 1000 100"), start)
        .unwrap();
    assert!(first["interfaces"][0]["rx"].is_null());
    let second = sampler
        .sample(
            &row("10400 4220\teth0 1400 220\tveth0 9000 4000"),
            start + std::time::Duration::from_secs(2),
        )
        .unwrap();
    assert_eq!(second["interfaces"][0]["rx"], 200.);
    assert_eq!(second["interfaces"][0]["tx"], 60.);
    assert!(second["interfaces"][1]["rx"].is_null());
    assert_eq!(second["rx"], 200.);
    let reset = sampler
        .sample(
            &row("9120 4230\teth0 20 30\tveth0 9100 4200"),
            start + std::time::Duration::from_secs(4),
        )
        .unwrap();
    assert!(reset["interfaces"][0]["rx"].is_null());
    assert_eq!(reset["rx"], 50.);
    assert_eq!(reset["tx"], 100.);
}

#[test]
fn core_deltas_follow_id_and_skip_discontinuities() -> Result<()> {
    let mut sampler = Sampler::default();
    let t = Instant::now();
    let row = |cpus: &str| {
        format!(
            "PORTLIGHT_BEGIN\ncpu 10 0 10 80 0 0 0 0\n{cpus}\n1000 400\n500 250\n120 80\n123.12\n0.21 0.25 0.41\nLinux test 6"
        )
    };
    let a = sampler.sample(&row("cpu0 5 0 0 5 0 0 0 0\ncpu3 0 0 0 10 0 0 0 0"), t)?;
    assert!(a["cores"]["0"].is_null());
    let b = sampler.sample(
        &row("cpu3 15 0 0 10 5 0 0 0\ncpu0 10 0 0 20 0 0 0 0\ncpu7 5 0 0 5 0 0 0 0"),
        t,
    )?;
    assert_eq!(b["cores"], json!({"0":25.0,"3":75.0,"7":null}));
    let c = sampler.sample(&row("cpu3 1 0 0 0 0 0 0 0"), t)?;
    assert_eq!(c["cores"], json!({"3":null}));
    assert!(utilization((10, 8), (10, 8)).is_none());
    Ok(())
}
