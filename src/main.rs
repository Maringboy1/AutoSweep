mod config;
mod sweeper;

use std::fs;
use std::path::Path;
use std::time::Duration;

const PID_FILE: &str = "/tmp/autosweep.pid";
const HOME_DIR: &str = "/home/komo";

fn now_str() -> String {
    use chrono::Local;
    Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

fn get_pid() -> Option<u32> {
    fs::read_to_string(PID_FILE).ok().and_then(|s| s.trim().parse().ok())
}

fn write_pid(pid: u32) {
    let _ = fs::write(PID_FILE, pid.to_string());
}

fn remove_pid() {
    let _ = fs::remove_file(PID_FILE);
}

fn is_running(pid: u32) -> bool {
    Path::new(&format!("/proc/{}", pid)).exists()
}

fn cmd_start() {
    if let Some(pid) = get_pid() {
        if is_running(pid) {
            println!("[i] AutoSweep is already running (PID {})", pid);
            return;
        }
        remove_pid();
    }

    let exe = std::env::current_exe().expect("[-] Can't get executable path");
    let child = match std::process::Command::new(&exe)
        .arg("daemon")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .stdin(std::process::Stdio::null())
        .spawn()
    {
        Ok(c) => c,
        Err(e) => {
            eprintln!("[-] Failed to start AutoSweep: {}", e);
            std::process::exit(1);
        }
    };

    let pid = child.id();
    write_pid(pid);
    println!("[+] AutoSweep daemon started (PID {})", pid);
}

fn cmd_stop() {
    if let Some(pid) = get_pid() {
        if is_running(pid) {
            let _ = std::process::Command::new("kill").arg(pid.to_string()).output();
            std::thread::sleep(Duration::from_millis(300));
            if !is_running(pid) {
                println!("[-] AutoSweep daemon stopped");
            } else {
                let _ = std::process::Command::new("kill").args(["-9", &pid.to_string()]).output();
                println!("[-] AutoSweep daemon force stopped");
            }
        }
        remove_pid();
    } else {
        println!("[i] AutoSweep is not running");
    }
}

fn cmd_status() {
    if let Some(pid) = get_pid() {
        if is_running(pid) {
            println!("  AutoSweep Status");
            println!("  Status:  Running");
            println!("  PID:     {}", pid);
            println!("  Config:  {}", config::path().display());
        } else {
            println!("  Status:  Stopped (stale PID)");
            remove_pid();
        }
    } else {
        println!("  Status:  Stopped");
    }
    println!("  Commands:");
    println!("    autosweep start   — Start daemon");
    println!("    autosweep stop    — Stop daemon");
    println!("    autosweep enable  — Enable boot autostart (systemd)");
    println!("    autosweep disable — Disable boot autostart");
    println!("    autosweep test    — Run one sweep cycle");
}

fn cmd_enable() {
    let home = std::env::var("HOME").unwrap_or_else(|_| HOME_DIR.to_string());
    let service_dir = format!("{}/.config/systemd/user", home);
    let service_path = format!("{}/autosweep.service", service_dir);

    let bin_path = format!("{}/.cargo/bin/autosweep", home);

    let service_content = format!(
        "[Unit]\n\
        Description=AutoSweep - Background Process Janitor\n\
        After=default.target\n\n\
        [Service]\n\
        Type=simple\n\
        ExecStart={} daemon\n\
        Restart=on-failure\n\
        RestartSec=5\n\n\
        [Install]\n\
        WantedBy=default.target\n",
        bin_path
    );

    let _ = fs::create_dir_all(&service_dir);
    match fs::write(&service_path, &service_content) {
        Ok(_) => {
            println!("[+] Systemd service created at {}", service_path);
            let _ = std::process::Command::new("systemctl")
                .args(["--user", "daemon-reload"])
                .output();
            let _ = std::process::Command::new("systemctl")
                .args(["--user", "enable", "autosweep"])
                .output();
            let _ = std::process::Command::new("systemctl")
                .args(["--user", "start", "autosweep"])
                .output();
            println!("[+] AutoSweep enabled at boot (systemd --user)");
            println!("[i] Run: systemctl --user status autosweep");
        }
        Err(e) => {
            eprintln!("[-] Failed to create service: {}", e);
        }
    }
}

fn cmd_disable() {
    let _ = std::process::Command::new("systemctl")
        .args(["--user", "stop", "autosweep"])
        .output();
    let _ = std::process::Command::new("systemctl")
        .args(["--user", "disable", "autosweep"])
        .output();

    let home = std::env::var("HOME").unwrap_or_else(|_| HOME_DIR.to_string());
    let service_path = format!("{}/.config/systemd/user/autosweep.service", home);
    let _ = fs::remove_file(&service_path);
    let _ = std::process::Command::new("systemctl")
        .args(["--user", "daemon-reload"])
        .output();

    cmd_stop();
    println!("[-] AutoSweep boot autostart disabled");
}

fn cmd_test() {
    println!("[*] Running one sweep cycle...");
    let cfg = config::load();
    let mut sweeper = sweeper::Sweeper::new(cfg);
    let actions = sweeper.sweep();
    if actions.is_empty() {
        println!("[i] No processes needed cleanup.");
    } else {
        for action in &actions {
            println!("  {}", action);
        }
    }
}

fn cmd_daemon() {
    let cfg = config::load();
    let my_pid = std::process::id();
    write_pid(my_pid);
    let mut sweeper = sweeper::Sweeper::new(cfg);

    loop {
        let actions = sweeper.sweep();
        for action in &actions {
            println!("{} {}", now_str(), action);
            if sweeper.config.notifications {
                let _ = std::process::Command::new("notify-send")
                    .args(["-a", "AutoSweep", &action])
                    .output();
            }
        }
        std::thread::sleep(Duration::from_secs(sweeper.config.interval_seconds));
    }
}

fn print_usage() {
    println!("AutoSweep v{} - Background Process Janitor", env!("CARGO_PKG_VERSION"));
    println!();
    println!("Usage: autosweep [COMMAND]");
    println!();
    println!("Commands:");
    println!("  start    Start the daemon");
    println!("  stop     Stop the daemon");
    println!("  status   Show daemon status");
    println!("  enable   Enable boot autostart (systemd)");
    println!("  disable  Disable boot autostart and stop");
    println!("  test     Run one sweep cycle (dry run)");
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let cmd = args.get(1).map(|s| s.as_str()).unwrap_or("status");

    match cmd {
        "start" => cmd_start(),
        "stop" => cmd_stop(),
        "status" => cmd_status(),
        "enable" => cmd_enable(),
        "disable" => cmd_disable(),
        "test" => cmd_test(),
        "daemon" => cmd_daemon(),
        "help" | "--help" | "-h" => print_usage(),
        "version" | "--version" | "-V" => {
            println!("AutoSweep v{}", env!("CARGO_PKG_VERSION"));
        }
        _ => {
            eprintln!("[-] Unknown command: {}", cmd);
            print_usage();
            std::process::exit(1);
        }
    }
}
