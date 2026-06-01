# AutoSweep

A Linux daemon that automatically kills orphaned child processes when their parent application closes.

## Problem

Applications like IDEs (Android Studio, VS Code) and browsers (Chromium, Firefox) frequently spawn background processes — `GradleDaemon`, `node`, `npm`, etc. When you close the parent app, these children often survive, consuming CPU and memory indefinitely. AutoSweep monitors for parent windows/processes going away and terminates their orphaned children.

## How It Works

1. Reads a JSON config file at `~/.config/autosweep/config.json` containing rules that map parent apps to their child processes.
2. On each sweep cycle (default: every 30 seconds), it scans `/proc` to enumerate running processes.
3. For each rule, it checks whether the parent is alive (via `xdotool` window class, falling back to process name lookup in `/proc`).
4. If the parent is gone, it starts a grace timer (default: 60 seconds). After the grace period elapses, it kills matching children.
5. Kill strategy: `SIGTERM` first, wait 300ms, then `SIGKILL` if still alive.
6. An **always-kill** list is swept every cycle regardless of parent state. A **protect list** prevents essential system processes from being killed.

## Requirements

- **Linux** (uses `/proc` filesystem — not portable to macOS/Windows)
- **Rust** (1.70+) to build from source, or a pre-compiled binary
- **xdotool** (optional) — enables window-class-based parent detection. Install: `sudo apt install xdotool`
- **systemd** (optional) — for boot autostart via `autosweep enable`
- **notify-send** (optional) — for desktop notifications when processes are killed

## Installation

### Build from source

```bash
# Clone the repository
git clone https://github.com/yourusername/autosweep.git
cd autosweep

# Build the release binary
cargo build --release

# Copy it somewhere in your PATH
cp target/release/autosweep ~/.cargo/bin/
```

### Using the pre-built binary

```bash
# If a pre-built binary is provided
chmod +x autosweep
sudo cp autosweep /usr/local/bin/
```

## Usage — Step by Step for New Users

### 1. Create the config directory and file

AutoSweep will generate a default config automatically on first run, but you can also create it manually:

```bash
mkdir -p ~/.config/autosweep
```

Then copy or create `~/.config/autosweep/config.json` (see [Configuration](#configuration) below).

### 2. Start the daemon

```bash
autosweep start
```

This forks a background process and writes its PID to `/tmp/autosweep.pid`.

### 3. Check its status

```bash
autosweep status
```

Example output:
```
  AutoSweep Status
  Status:  Running
  PID:     12345
  Config:  /home/user/.config/autosweep/config.json
```

### 4. Run a test cycle (dry run)

```bash
autosweep test
```

This runs one sweep cycle immediately and prints what it *would* do without actually killing anything (it performs the kills, but you can see the output to verify your config).

### 5. Enable autostart on boot (systemd)

```bash
autosweep enable
```

This creates a `systemd --user` service unit at `~/.config/systemd/user/autosweep.service`, enables it, and starts it.

Check the service status:
```bash
systemctl --user status autosweep
```

### 6. Stop the daemon

```bash
autosweep stop
```

### 7. Disable boot autostart

```bash
autosweep disable
```

This stops the daemon, disables and removes the systemd service, and runs `systemctl daemon-reload`.

## CLI Commands

| Command | Description |
|---|---|
| `autosweep` (no args) | Show status (same as `autosweep status`) |
| `autosweep start` | Fork a background daemon process |
| `autosweep stop` | Kill the daemon (SIGTERM → SIGKILL) |
| `autosweep status` | Show whether the daemon is running |
| `autosweep enable` | Install and enable systemd user service for boot autostart |
| `autosweep disable` | Remove systemd service and stop daemon |
| `autosweep test` | Run one sweep cycle immediately and log results |
| `autosweep help` | Show usage information |
| `autosweep version` | Print version number |

## Configuration

AutoSweep reads `~/.config/autosweep/config.json`. If the file doesn't exist, a default config is created automatically on first run.

### Config structure

```json
{
  "interval_seconds": 30,
  "grace_seconds": 60,
  "use_window_check": true,
  "notifications": false,
  "always_kill": ["libinput-debug-events"],
  "protect_processes": [
    "code", "opencode", "chromium", "chrome", "firefox",
    "Xorg", "systemd", "xfce", "picom", "Thunar",
    "xfdesktop", "xfce4-panel", "xfce4-taskmanager",
    "qterminal", "dbus", "polkitd", "NetworkManager",
    "wpa_supplicant", "lightdm", "kworker", "kdamond",
    "kswapd", "discord", "slack", "spotify", "xfwm4",
    "xfce4-session", "xfce4-notifyd", "xfce4-power-manager"
  ],
  "rules": [
    {
      "parent": "studio",
      "window_class": "jetbrains-studio",
      "children": ["GradleDaemon"]
    },
    {
      "parent": "code",
      "window_class": "Code",
      "children": ["node", "npm"]
    },
    {
      "parent": "chromium",
      "window_class": "chromium",
      "children": ["chromium"]
    },
    {
      "parent": "discord",
      "window_class": "discord",
      "children": ["discord"]
    }
  ]
}
```

### Fields

| Field | Default | Description |
|---|---|---|
| `interval_seconds` | `30` | How often to run the sweep cycle |
| `grace_seconds` | `60` | How long to wait after parent disappears before killing children |
| `use_window_check` | `true` | Use `xdotool` to detect parent via window class (falls back to process name) |
| `notifications` | `false` | Show desktop notifications when processes are killed |
| `always_kill` | `["libinput-debug-events"]` | Processes to kill every cycle, regardless of parent state |
| `protect_processes` | *(see default)* | Process names that must never be killed |
| `rules` | `[]` | List of parent→children mapping rules |

### Rule fields

| Field | Description |
|---|---|
| `parent` | Name of the parent process (used for `/proc` lookup) |
| `window_class` | X11 window class for `xdotool` detection (e.g., `"Code"` for VS Code) |
| `children` | List of child process names to kill when parent is gone |

### Protect and Always-Kill lists

- **protect_processes:** System/essential processes that should never be killed, even if they match a rule or the always-kill list. Add your DE components, terminal, browser, etc.
- **always_kill:** Processes that should be killed every sweep cycle unconditionally (useful for annoying debug tools or background tasks you never want running). Checking is still subject to the protect list.

## Example: Adding a new rule

Suppose you use Firefox and want to kill leftover `firefox` processes after closing all windows:

```json
{
  "parent": "firefox",
  "window_class": "firefox",
  "children": ["firefox"]
}
```

Add this to the `"rules"` array in your config, save, and run `autosweep test` to verify.

## Logging

When running as a daemon, actions are logged to stdout (redirected to null by default when started with `autosweep start`). To see live output, run the daemon manually:

```bash
/path/to/autosweep daemon
```

If `notifications` is enabled in config, desktop notifications are shown via `notify-send`.

## License

MIT
