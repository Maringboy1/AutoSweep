use std::collections::HashMap;
use std::fs;
use std::time::{Duration, Instant};

use crate::config::{self, Config};

struct ProcessInfo {
    pid: u32,
    comm: String,
    cmdline: String,
}

fn read_cmdline(pid: u32) -> Option<String> {
    let raw = fs::read_to_string(format!("/proc/{}/cmdline", pid)).ok()?;
    Some(raw.replace('\0', " ").trim().to_string())
}

fn read_comm(pid: u32) -> Option<String> {
    let raw = fs::read_to_string(format!("/proc/{}/comm", pid)).ok()?;
    Some(raw.trim().to_string())
}

fn all_pids() -> Vec<u32> {
    let mut pids = Vec::new();
    let dir = match fs::read_dir("/proc") {
        Ok(d) => d,
        Err(_) => return pids,
    };
    for entry in dir.flatten() {
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if let Ok(pid) = name_str.parse::<u32>() {
            pids.push(pid);
        }
    }
    pids
}

fn get_process_info(pid: u32) -> Option<ProcessInfo> {
    let comm = read_comm(pid)?;
    let cmdline = read_cmdline(pid).unwrap_or_default();
    Some(ProcessInfo { pid, comm, cmdline })
}

fn process_matches(proc: &ProcessInfo, pattern: &str) -> bool {
    let pattern_lower = pattern.to_lowercase();
    proc.comm.to_lowercase() == pattern_lower
        || proc.comm.to_lowercase().contains(&pattern_lower)
        || proc.cmdline.to_lowercase().contains(&pattern_lower)
}

fn is_protected(proc: &ProcessInfo, protect_list: &[String]) -> bool {
    let comm_lower = proc.comm.to_lowercase();
    for name in protect_list {
        let n = name.to_lowercase();
        if comm_lower == n || comm_lower.contains(&n) {
            return true;
        }
    }
    false
}

fn any_process_matches(pattern: &str) -> bool {
    for pid in all_pids() {
        if let Some(proc) = get_process_info(pid) {
            if process_matches(&proc, pattern) {
                return true;
            }
        }
    }
    false
}

fn app_has_windows(window_class: &str) -> Option<bool> {
    let output = std::process::Command::new("xdotool")
        .args(["search", "--class", window_class])
        .output()
        .ok()?;

    let stdout = String::from_utf8_lossy(&output.stdout);
    Some(!stdout.trim().is_empty())
}

fn kill_process(pid: u32, reason: &str, log: &mut Vec<String>) {
    let proc = get_process_info(pid);
    let comm = proc.as_ref().map(|p| &p.comm).unwrap_or(&"?".to_string()).clone();
    let _cmdline = proc.as_ref().map(|p| &p.cmdline).unwrap_or(&"".to_string()).clone();

    let pid_str = pid.to_string();

    // SIGTERM
    let _term_ok = std::process::Command::new("kill")
        .arg(&pid_str)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);

    std::thread::sleep(Duration::from_millis(300));

    if !std::path::Path::new(&format!("/proc/{}", pid)).exists() {
        log.push(format!("[killed] PID {} ({}) — {}", pid, comm, reason));
        return;
    }

    // SIGKILL if still alive
    let kill_ok = std::process::Command::new("kill")
        .args(["-9", &pid_str])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);

    std::thread::sleep(Duration::from_millis(150));

    let status = if !std::path::Path::new(&format!("/proc/{}", pid)).exists() {
        "killed"
    } else if kill_ok {
        "failed (refused SIGKILL)"
    } else {
        "failed"
    };

    log.push(format!("[{}] PID {} ({}) — {}", status, pid, comm, reason));
}

pub struct Sweeper {
    pub config: Config,
    parent_gone_since: HashMap<String, Instant>,
    xdotool_available: bool,
}

impl Sweeper {
    pub fn new(config: Config) -> Self {
        let xdotool = std::process::Command::new("which")
            .arg("xdotool")
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false);

        if !xdotool && config.use_window_check {
            eprintln!("[i] xdotool not found. Window checking disabled. Install with: sudo apt install xdotool");
        }

        Sweeper {
            config,
            parent_gone_since: HashMap::new(),
            xdotool_available: xdotool,
        }
    }

    pub fn sweep(&mut self) -> Vec<String> {
        let mut log = Vec::new();

        for rule in &self.config.rules {
            let parent_alive = self.is_parent_alive(rule);

            if parent_alive {
                self.parent_gone_since.remove(&rule.parent);
                continue;
            }

            // Parent not alive — check grace period
            let now = Instant::now();
            let should_kill = match self.parent_gone_since.get(&rule.parent) {
                Some(since) => now.duration_since(*since) >= Duration::from_secs(self.config.grace_seconds),
                None => {
                    self.parent_gone_since.insert(rule.parent.clone(), now);
                    false
                }
            };

            if !should_kill {
                continue;
            }

            // Grace period elapsed — kill children
            for child_pattern in &rule.children {
                for pid in all_pids() {
                    let proc = match get_process_info(pid) {
                        Some(p) => p,
                        None => continue,
                    };

                    if is_protected(&proc, &self.config.protect_processes) {
                        continue;
                    }

                    if process_matches(&proc, child_pattern) {
                        let reason = format!("parent '{}' closed, matched '{}'", rule.parent, child_pattern);
                        kill_process(pid, &reason, &mut log);
                    }
                }
            }
        }

        // Always-kill list — kill these every cycle regardless of parent
        for pattern in &self.config.always_kill {
            for pid in all_pids() {
                let proc = match get_process_info(pid) {
                    Some(p) => p,
                    None => continue,
                };
                if is_protected(&proc, &self.config.protect_processes) {
                    continue;
                }
                if process_matches(&proc, pattern) {
                    let reason = format!("always_kill rule matched '{}'", pattern);
                    kill_process(pid, &reason, &mut log);
                }
            }
        }

        log
    }

    fn is_parent_alive(&self, rule: &config::Rule) -> bool {
        if self.config.use_window_check && self.xdotool_available {
            if let Some(wc) = &rule.window_class {
                if let Some(has_windows) = app_has_windows(wc) {
                    return has_windows;
                }
            }
            // Fallback: try parent name as window class
            if let Some(has_windows) = app_has_windows(&rule.parent) {
                return has_windows;
            }
        }

        // Fallback: check by process name
        any_process_matches(&rule.parent)
    }
}
