//! memprobe — launch a game as our descendant (so Yama ptrace_scope=1 lets us read it) and find
//! values in its memory Cheat-Engine style. Read-only: never attaches, pauses or writes.
//!
//! Usage: memprobe <ctl_dir> <exe_name> -- <launch command...>
//! Commands are read line by line from <ctl_dir>/cmd (a FIFO); results go to <ctl_dir>/out.log,
//! each command's output ending with "=== done: <command>".
use std::collections::HashSet;
use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::FileExt;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Debug)]
enum Ty {
    U8,
    U16,
    I32,
    I64,
    F32,
    F64,
}

impl Ty {
    fn parse(s: &str) -> Option<Ty> {
        Some(match s {
            "u8" => Ty::U8,
            "u16" => Ty::U16,
            "i32" | "u32" => Ty::I32,
            "i64" | "u64" => Ty::I64,
            "f32" => Ty::F32,
            "f64" => Ty::F64,
            _ => return None,
        })
    }
    fn size(self) -> usize {
        match self {
            Ty::U8 => 1,
            Ty::U16 => 2,
            Ty::I32 | Ty::F32 => 4,
            Ty::I64 | Ty::F64 => 8,
        }
    }
    fn align(self) -> usize {
        self.size()
    }
    fn read(self, b: &[u8]) -> f64 {
        match self {
            Ty::U8 => b[0] as f64,
            Ty::U16 => u16::from_le_bytes([b[0], b[1]]) as f64,
            Ty::I32 => i32::from_le_bytes(b[..4].try_into().unwrap()) as f64,
            Ty::I64 => i64::from_le_bytes(b[..8].try_into().unwrap()) as f64,
            Ty::F32 => f32::from_le_bytes(b[..4].try_into().unwrap()) as f64,
            Ty::F64 => f64::from_le_bytes(b[..8].try_into().unwrap()),
        }
    }
    fn eq(self, a: f64, b: f64) -> bool {
        match self {
            Ty::F32 | Ty::F64 => (a - b).abs() <= 0.01_f64.max(b.abs() * 1e-4),
            _ => a == b,
        }
    }
}

struct Region {
    start: u64,
    end: u64,
    desc: String,
}

fn regions(pid: u32) -> Vec<Region> {
    let Ok(maps) = fs::read_to_string(format!("/proc/{pid}/maps")) else { return vec![] };
    maps.lines()
        .filter_map(|l| {
            let mut it = l.split_whitespace();
            let range = it.next()?;
            let perms = it.next()?;
            if !perms.starts_with("rw") {
                return None;
            }
            let rest: Vec<&str> = it.collect();
            let path = rest.get(3..).map(|p| p.join(" ")).unwrap_or_default();
            if path.starts_with("[v") || path.starts_with("/dev/") || path.contains("memfd:") && path.contains("pulse") {
                return None;
            }
            let (a, b) = range.split_once('-')?;
            Some(Region { start: u64::from_str_radix(a, 16).ok()?, end: u64::from_str_radix(b, 16).ok()?, desc: path })
        })
        .collect()
}

fn region_of(regs: &[Region], addr: u64) -> String {
    regs.iter()
        .find(|r| addr >= r.start && addr < r.end)
        .map(|r| format!("{}+0x{:x}", if r.desc.is_empty() { "anon".to_string() } else { r.desc.rsplit('/').next().unwrap_or("").to_string() }, addr - r.start))
        .unwrap_or_else(|| "?".into())
}

fn descendants(root: u32) -> Vec<u32> {
    let mut parent_of = vec![];
    if let Ok(rd) = fs::read_dir("/proc") {
        for e in rd.flatten() {
            let Ok(pid) = e.file_name().to_string_lossy().parse::<u32>() else { continue };
            let Ok(stat) = fs::read_to_string(format!("/proc/{pid}/stat")) else { continue };
            let Some(after) = stat.rsplit_once(')').map(|x| x.1) else { continue };
            let ppid: u32 = after.split_whitespace().nth(1).and_then(|x| x.parse().ok()).unwrap_or(0);
            parent_of.push((pid, ppid));
        }
    }
    let mut set: HashSet<u32> = HashSet::from([root]);
    loop {
        let before = set.len();
        for &(p, pp) in &parent_of {
            if set.contains(&pp) {
                set.insert(p);
            }
        }
        if set.len() == before {
            break;
        }
    }
    set.remove(&root);
    set.into_iter().collect()
}

fn find_game(root: u32, exe: &str) -> Option<u32> {
    let exe_l = exe.to_lowercase();
    let mut best: Option<(u32, u64)> = None;
    for pid in descendants(root) {
        let comm = fs::read_to_string(format!("/proc/{pid}/comm")).unwrap_or_default().to_lowercase();
        let cmd = fs::read(format!("/proc/{pid}/cmdline")).unwrap_or_default();
        let cmd = String::from_utf8_lossy(&cmd).to_lowercase();
        if comm.trim() == exe_l || cmd.split('\0').next().is_some_and(|a0| a0.replace('\\', "/").ends_with(&exe_l)) {
            let rss = fs::read_to_string(format!("/proc/{pid}/statm"))
                .ok()
                .and_then(|s| s.split_whitespace().nth(1)?.parse::<u64>().ok())
                .unwrap_or(0);
            if best.map_or(true, |(_, r)| rss > r) {
                best = Some((pid, rss));
            }
        }
    }
    best.map(|b| b.0)
}

struct Cands {
    ty: Ty,
    addrs: Vec<u64>,
    last: Vec<f64>,
}

struct Probe {
    root: u32,
    exe: String,
    pid: Option<u32>,
    cands: Option<Cands>,
    watches: Arc<Mutex<Vec<(u64, Ty, String)>>>,
}

impl Probe {
    fn game(&mut self, out: &mut dyn Write) -> Option<(u32, File)> {
        if self.pid.map_or(true, |p| !std::path::Path::new(&format!("/proc/{p}")).exists()) {
            self.pid = find_game(self.root, &self.exe);
        }
        let Some(pid) = self.pid else {
            let _ = writeln!(out, "game process {} not found among descendants of {}", self.exe, self.root);
            return None;
        };
        match File::open(format!("/proc/{pid}/mem")) {
            Ok(f) => Some((pid, f)),
            Err(e) => {
                let _ = writeln!(out, "cannot open /proc/{pid}/mem: {e}");
                None
            }
        }
    }

    fn first_scan(&mut self, ty: Ty, val: f64, out: &mut dyn Write) {
        let Some((pid, mem)) = self.game(out) else { return };
        let t0 = Instant::now();
        let regs = regions(pid);
        let total: u64 = regs.iter().map(|r| r.end - r.start).sum();
        let mut addrs = Vec::new();
        let mut last = Vec::new();
        let mut buf = vec![0u8; 4 << 20];
        let mut read_bytes = 0u64;
        let mut failed = 0u64;
        for r in &regs {
            let mut pos = r.start;
            while pos < r.end {
                let n = ((r.end - pos) as usize).min(buf.len());
                match mem.read_at(&mut buf[..n], pos) {
                    Ok(got) if got > 0 => {
                        read_bytes += got as u64;
                        let step = ty.align();
                        let mut i = 0;
                        while i + ty.size() <= got {
                            let v = ty.read(&buf[i..]);
                            if ty.eq(v, val) {
                                addrs.push(pos + i as u64);
                                last.push(v);
                                if addrs.len() > 150_000_000 {
                                    let _ = writeln!(out, "too many hits; pick a more distinctive value");
                                    return;
                                }
                            }
                            i += step;
                        }
                        pos += got as u64;
                    }
                    _ => {
                        failed += n as u64;
                        pos += n as u64;
                    }
                }
            }
        }
        let _ = writeln!(
            out,
            "pid {pid}: scanned {:.2} GB of {:.2} GB rw memory ({} regions, {:.2} GB unreadable) in {:.1}s -> {} hits",
            read_bytes as f64 / 1e9,
            total as f64 / 1e9,
            regs.len(),
            failed as f64 / 1e9,
            t0.elapsed().as_secs_f64(),
            addrs.len()
        );
        self.cands = Some(Cands { ty, addrs, last });
    }

    fn next_scan(&mut self, cond: &str, out: &mut dyn Write) {
        let Some((_, mem)) = self.game(out) else { return };
        let Some(c) = self.cands.as_mut() else {
            let _ = writeln!(out, "no candidates; run scan first");
            return;
        };
        let ty = c.ty;
        let target: Option<f64> = cond.parse().ok();
        let mut buf = [0u8; 8];
        let (mut na, mut nl) = (Vec::new(), Vec::new());
        for (i, &a) in c.addrs.iter().enumerate() {
            if mem.read_at(&mut buf[..ty.size()], a).map_or(true, |n| n < ty.size()) {
                continue;
            }
            let v = ty.read(&buf);
            let old = c.last[i];
            let keep = match (cond, target) {
                (_, Some(t)) => ty.eq(v, t),
                ("changed", _) => !ty.eq(v, old),
                ("unchanged", _) => ty.eq(v, old),
                ("increased", _) => v > old && !ty.eq(v, old),
                ("decreased", _) => v < old && !ty.eq(v, old),
                _ => false,
            };
            if keep {
                na.push(a);
                nl.push(v);
            }
        }
        let _ = writeln!(out, "{} -> {} candidates", c.addrs.len(), na.len());
        c.addrs = na;
        c.last = nl;
    }

    fn list(&mut self, n: usize, out: &mut dyn Write) {
        let Some((pid, mem)) = self.game(out) else { return };
        let regs = regions(pid);
        let Some(c) = self.cands.as_ref() else { return };
        let mut buf = [0u8; 8];
        for &a in c.addrs.iter().take(n) {
            let v = mem.read_at(&mut buf[..c.ty.size()], a).map(|_| c.ty.read(&buf)).unwrap_or(f64::NAN);
            let _ = writeln!(out, "0x{a:x}  {v}  {}", region_of(&regs, a));
        }
        if c.addrs.len() > n {
            let _ = writeln!(out, "... {} more", c.addrs.len() - n);
        }
    }
}

struct Module {
    base: u64,
    end: u64,
}

fn module_range(pid: u32, exe: &str) -> Option<Module> {
    let maps = fs::read_to_string(format!("/proc/{pid}/maps")).ok()?;
    let exe_l = exe.to_lowercase();
    let mut lo = u64::MAX;
    let mut hi = 0u64;
    for l in maps.lines() {
        if !l.to_lowercase().ends_with(&exe_l) {
            continue;
        }
        let range = l.split_whitespace().next()?;
        let (a, b) = range.split_once('-')?;
        lo = lo.min(u64::from_str_radix(a, 16).ok()?);
        hi = hi.max(u64::from_str_radix(b, 16).ok()?);
    }
    (lo < hi).then_some(Module { base: lo, end: hi })
}

/// Reverse pointer scan: find chains  [exe+rva] -> +o1 -> ... -> target.
/// Each level scans all readable memory once for qwords pointing within `max_off` below a target.
fn ptrscan(pid: u32, exe: &str, target: u64, max_off: u64, depth: usize, out: &mut dyn Write) {
    let Ok(mem) = File::open(format!("/proc/{pid}/mem")) else { return };
    let Some(module) = module_range(pid, exe) else {
        let _ = writeln!(out, "module {exe} not found in maps");
        return;
    };
    let _ = writeln!(out, "{exe} image 0x{:x}-0x{:x}", module.base, module.end);
    // Include read-only mappings of the image too (pointers can live in .rdata/.data sections).
    let maps = fs::read_to_string(format!("/proc/{pid}/maps")).unwrap_or_default();
    let mut regs: Vec<(u64, u64)> = vec![];
    for l in maps.lines() {
        let mut it = l.split_whitespace();
        let (Some(range), Some(perms)) = (it.next(), it.next()) else { continue };
        if !perms.starts_with('r') || l.contains("[v") || l.contains("/dev/") {
            continue;
        }
        let Some((a, b)) = range.split_once('-') else { continue };
        let (Ok(a), Ok(b)) = (u64::from_str_radix(a, 16), u64::from_str_radix(b, 16)) else { continue };
        let is_image = a >= module.base && b <= module.end;
        if perms.starts_with("rw") || is_image {
            regs.push((a, b));
        }
    }
    // node: (address, index of parent node or usize::MAX, offset to parent)
    let mut nodes: Vec<(u64, usize, u64)> = vec![(target, usize::MAX, 0)];
    let mut frontier: Vec<usize> = vec![0];
    let mut results: Vec<String> = vec![];
    let mut buf = vec![0u8; 4 << 20];
    for level in 1..=depth {
        let mut sorted: Vec<(u64, usize)> = frontier.iter().map(|&i| (nodes[i].0, i)).collect();
        sorted.sort_unstable();
        let (lo, hi) = (sorted[0].0.saturating_sub(max_off), sorted[sorted.len() - 1].0);
        let mut next: Vec<usize> = vec![];
        let t0 = Instant::now();
        for &(a, b) in &regs {
            let mut pos = a;
            while pos < b {
                let n = ((b - pos) as usize).min(buf.len());
                let got = match mem.read_at(&mut buf[..n], pos) {
                    Ok(g) if g > 0 => g,
                    _ => {
                        pos += n as u64;
                        continue;
                    }
                };
                let mut i = 0;
                while i + 8 <= got {
                    let v = u64::from_le_bytes(buf[i..i + 8].try_into().unwrap());
                    if v >= lo && v <= hi {
                        let mut k = sorted.partition_point(|&(t, _)| t < v);
                        while k < sorted.len() && sorted[k].0 - v <= max_off {
                            let loc = pos + i as u64;
                            let parent = sorted[k].1;
                            if nodes.len() < 3_000_000 {
                                nodes.push((loc, parent, sorted[k].0 - v));
                                let id = nodes.len() - 1;
                                if loc >= module.base && loc < module.end {
                                    let mut chain = format!("[{exe}+0x{:x}]", loc - module.base);
                                    let mut cur = id;
                                    while nodes[cur].1 != usize::MAX {
                                        chain.push_str(&format!(" +0x{:x}", nodes[cur].2));
                                        cur = nodes[cur].1;
                                        if nodes[cur].1 != usize::MAX {
                                            chain.push_str(" ->");
                                        }
                                    }
                                    results.push(chain);
                                } else {
                                    next.push(id);
                                }
                            }
                            k += 1;
                        }
                    }
                    i += 8;
                }
                pos += got as u64;
            }
        }
        let _ = writeln!(
            out,
            "level {level}: {} pointers found ({} static so far) in {:.1}s",
            next.len(),
            results.len(),
            t0.elapsed().as_secs_f64()
        );
        if next.is_empty() {
            break;
        }
        if next.len() > 400_000 {
            let _ = writeln!(out, "frontier capped at 400000");
            next.truncate(400_000);
        }
        frontier = next;
    }
    results.sort_by_key(|r| r.matches("->").count());
    for r in results.iter().take(60) {
        let _ = writeln!(out, "{r}");
    }
    if results.len() > 60 {
        let _ = writeln!(out, "... {} more chains", results.len() - 60);
    }
    let _ = fs::write("/tmp/claude-1000/-home-radu-Claude-Code/3bedeb4c-3454-4556-b189-fec43aef2ea7/scratchpad/chains.txt", results.join("\n"));
}

/// Follow "[exe+0xRVA] +0xA -> +0xB ..." and read an i32 at the end.
fn follow(pid: u32, exe: &str, chain: &str) -> Result<(u64, i32), String> {
    let mem = File::open(format!("/proc/{pid}/mem")).map_err(|e| e.to_string())?;
    let module = module_range(pid, exe).ok_or("module not found")?;
    let rva_s = chain.split(']').next().and_then(|s| s.rsplit("+0x").next()).ok_or("bad chain")?;
    let rva = u64::from_str_radix(rva_s, 16).map_err(|e| e.to_string())?;
    let offs: Vec<u64> = chain
        .split(']')
        .nth(1)
        .unwrap_or("")
        .split("->")
        .filter_map(|s| u64::from_str_radix(s.trim().trim_start_matches("+0x"), 16).ok())
        .collect();
    let mut addr = module.base + rva;
    for (i, off) in offs.iter().enumerate() {
        let mut b = [0u8; 8];
        mem.read_at(&mut b, addr).map_err(|e| format!("read 0x{addr:x}: {e}"))?;
        addr = u64::from_le_bytes(b) + off;
        if i + 1 == offs.len() {
            break;
        }
    }
    let mut b = [0u8; 4];
    mem.read_at(&mut b, addr).map_err(|e| format!("read 0x{addr:x}: {e}"))?;
    Ok((addr, i32::from_le_bytes(b)))
}

fn start_watcher(pid_hint: Arc<Mutex<Option<u32>>>, watches: Arc<Mutex<Vec<(u64, Ty, String)>>>, log: Arc<Mutex<File>>, stop: Arc<AtomicBool>) {
    std::thread::spawn(move || {
        let mut last: Vec<f64> = vec![];
        let t0 = Instant::now();
        while !stop.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(200));
            let Some(pid) = *pid_hint.lock().unwrap() else { continue };
            let w = watches.lock().unwrap().clone();
            if w.is_empty() {
                last.clear();
                continue;
            }
            let Ok(mem) = File::open(format!("/proc/{pid}/mem")) else { continue };
            last.resize(w.len(), f64::NAN);
            for (i, (a, ty, label)) in w.iter().enumerate() {
                let mut buf = [0u8; 8];
                let v = mem.read_at(&mut buf[..ty.size()], *a).map(|_| ty.read(&buf)).unwrap_or(f64::NAN);
                if !(v == last[i] || v.is_nan() && last[i].is_nan()) {
                    let _ = writeln!(log.lock().unwrap(), "[watch {:>7.1}s] {label} 0x{a:x} = {v}", t0.elapsed().as_secs_f64());
                    last[i] = v;
                }
            }
        }
    });
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let sep = args.iter().position(|a| a == "--").expect("usage: memprobe <ctl_dir> <exe> -- <cmd...>");
    let ctl = std::path::PathBuf::from(&args[1]);
    let exe = args[2].clone();
    let cmd = &args[sep + 1..];
    fs::create_dir_all(&ctl).unwrap();
    let fifo = ctl.join("cmd");
    let _ = fs::remove_file(&fifo);
    let st = Command::new("mkfifo").arg(&fifo).status().expect("mkfifo");
    assert!(st.success());
    let log = Arc::new(Mutex::new(OpenOptions::new().create(true).append(true).open(ctl.join("out.log")).unwrap()));

    // With no command, attach to an already-running game anywhere (Wine sets PR_SET_PTRACER_ANY).
    let root = if cmd.is_empty() {
        writeln!(log.lock().unwrap(), "memprobe {} attaching to running {}", std::process::id(), args[2]).unwrap();
        1
    } else {
        let child = Command::new(&cmd[0])
            .args(&cmd[1..])
            .stdin(Stdio::null())
            .stdout(File::create(ctl.join("game.log")).unwrap())
            .stderr(File::create(ctl.join("game.err.log")).unwrap())
            .spawn()
            .expect("launch failed");
        writeln!(log.lock().unwrap(), "memprobe {} launched child {} : {:?}", std::process::id(), child.id(), cmd).unwrap();
        std::process::id()
    };

    let watches = Arc::new(Mutex::new(Vec::new()));
    let pid_hint = Arc::new(Mutex::new(None));
    let stop = Arc::new(AtomicBool::new(false));
    start_watcher(pid_hint.clone(), watches.clone(), log.clone(), stop.clone());
    let mut probe = Probe { root, exe, pid: None, cands: None, watches: watches.clone() };

    loop {
        let f = File::open(&fifo).expect("open fifo");
        for line in BufReader::new(f).lines().map_while(Result::ok) {
            let line = line.trim().to_string();
            if line.is_empty() {
                continue;
            }
            let mut out: Vec<u8> = Vec::new();
            let parts: Vec<&str> = line.split_whitespace().collect();
            match parts.as_slice() {
                ["pid"] => {
                    probe.pid = find_game(root, &probe.exe);
                    let _ = writeln!(out, "game pid: {:?}; descendants: {}", probe.pid, descendants(root).len());
                }
                ["regions"] => {
                    if let Some(pid) = probe.game(&mut out).map(|g| g.0) {
                        let regs = regions(pid);
                        let total: u64 = regs.iter().map(|r| r.end - r.start).sum();
                        let _ = writeln!(out, "{} rw regions, {:.2} GB", regs.len(), total as f64 / 1e9);
                    }
                }
                ["scan", ty, v] => match (Ty::parse(ty), v.parse::<f64>()) {
                    (Some(t), Ok(v)) => probe.first_scan(t, v, &mut out),
                    _ => {
                        let _ = writeln!(out, "bad scan args");
                    }
                },
                ["next", cond] => probe.next_scan(cond, &mut out),
                ["list"] => probe.list(40, &mut out),
                ["list", n] => probe.list(n.parse().unwrap_or(40), &mut out),
                ["watch", addr, ty, label @ ..] => {
                    let a = u64::from_str_radix(addr.trim_start_matches("0x"), 16);
                    match (a, Ty::parse(ty)) {
                        (Ok(a), Some(t)) => {
                            probe.watches.lock().unwrap().push((a, t, label.join(" ")));
                            let _ = writeln!(out, "watching 0x{a:x}");
                        }
                        _ => {
                            let _ = writeln!(out, "bad watch args");
                        }
                    }
                }
                ["watchall", ty] => {
                    if let (Some(c), Some(t)) = (probe.cands.as_ref(), Ty::parse(ty)) {
                        let mut w = probe.watches.lock().unwrap();
                        for (i, &a) in c.addrs.iter().take(64).enumerate() {
                            w.push((a, t, format!("c{i}")));
                        }
                        let _ = writeln!(out, "watching {} candidates", w.len());
                    }
                }
                ["ptrscan", addr, max_off, depth] => {
                    let a = u64::from_str_radix(addr.trim_start_matches("0x"), 16).unwrap_or(0);
                    let m = u64::from_str_radix(max_off.trim_start_matches("0x"), 16).unwrap_or(0x1000);
                    let d: usize = depth.parse().unwrap_or(3);
                    if let Some((pid, _)) = probe.game(&mut out) {
                        let exe = probe.exe.clone();
                        ptrscan(pid, &exe, a, m, d, &mut out);
                    }
                }
                ["follow", rest @ ..] => {
                    let chain = rest.join(" ");
                    if let Some((pid, _)) = probe.game(&mut out) {
                        let exe = probe.exe.clone();
                        match follow(pid, &exe, &chain) {
                            Ok((a, v)) => {
                                let _ = writeln!(out, "{chain} => 0x{a:x} = {v}");
                            }
                            Err(e) => {
                                let _ = writeln!(out, "{chain} => error {e}");
                            }
                        }
                    }
                }
                ["unwatch"] => {
                    probe.watches.lock().unwrap().clear();
                    let _ = writeln!(out, "watches cleared");
                }
                ["quit"] => {
                    stop.store(true, Ordering::Relaxed);
                    let _ = writeln!(log.lock().unwrap(), "=== done: quit (game keeps running)");
                    return;
                }
                _ => {
                    let _ = writeln!(out, "unknown command");
                }
            }
            *pid_hint.lock().unwrap() = probe.pid;
            let mut l = log.lock().unwrap();
            let _ = l.write_all(&out);
            let _ = writeln!(l, "=== done: {line}");
        }
    }
}
