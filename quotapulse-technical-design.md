# QuotaPulse for Linux
## Technical Design & Implementation Plan

**Status:** Initial Technical Design  
**Target Platform:** Fedora Linux / GNOME  
**Primary Use Case:** Monitor Codex usage limits and available usage resets from the Linux system tray  
**Initial Scope:** Single Codex account  
**Architecture Goal:** Multi-account ready and provider-extensible  
**Recommended Stack:** Rust + Tokio + Serde + ksni/zbus  
**UI Approach:** Native StatusNotifierItem / system tray, without GTK for the MVP

---

# 1. Overview

QuotaPulse is a lightweight Linux background application that displays Codex usage information directly from the desktop panel/system tray.

The initial version focuses only on Codex usage monitoring, including:

- 5-hour usage limit
- Weekly usage limit
- Remaining quota percentage
- Time until quota reset
- Number of available usage resets
- Credits, if available
- Manual refresh
- Automatic refresh
- Basic connection/error status

The application should use as little memory and CPU as possible while remaining simple to maintain.

The architecture must also be prepared for future support for:

- Multiple Codex accounts
- Claude Code
- OpenCode
- DeepSeek
- Other coding assistants or AI providers

Those integrations are explicitly **out of scope for the initial implementation**. They are only considered in the architecture so the application does not need a major rewrite later.

The product name **QuotaPulse** is intentionally independent of any single AI provider. Codex is the first provider integration, not the application identity.

---

# 2. Technology Decision

## 2.1 Selected Stack

The selected stack is:

```text
Rust
├── Tokio
├── Serde / serde_json
├── ksni
├── zbus
└── tracing
```

No GTK, Electron, Tauri, browser engine, or web server is required for the MVP.

### Core dependencies

| Library | Responsibility |
|---|---|
| `tokio` | Async runtime and background polling |
| `serde` | Data serialization/deserialization |
| `serde_json` | JSON-RPC message handling |
| `ksni` | StatusNotifierItem / tray integration |
| `zbus` | Linux D-Bus integration |
| `tracing` | Structured application logging |
| `tracing-subscriber` | Log output configuration |
| `thiserror` | Typed application errors |
| `chrono` | Date/time conversion and reset calculations |
| `uuid` | Internal IDs for accounts/providers if needed |

Optional later:

| Library | Use |
|---|---|
| `notify` | Watch configuration changes |
| `keyring` | Secure credential integration |
| `reqwest` | Future HTTP-based provider adapters |
| `toml` | Human-readable configuration format |

---

# 3. Why Rust

Rust is selected because the application is intended to remain active for long periods.

The most important characteristics are:

- Low idle memory usage
- Very low CPU usage while inactive
- Native compiled binary
- Fast startup
- No runtime dependency
- Strong async support
- Good Linux/D-Bus support
- Good fit for persistent background applications
- Easy packaging as a single executable

Compared with Electron/Tauri or a full GTK application, the MVP can remain significantly smaller because the UI is implemented using the system tray protocol instead of a dedicated window.

The trade-off is slightly higher implementation complexity than JavaScript or Python, but for a persistent utility application the runtime and maintainability benefits are more important.

---

# 4. High-Level Architecture

```text
┌─────────────────────────────────────────┐
│               QuotaPulse                │
│                                         │
│  ┌───────────────────────────────────┐  │
│  │ Tray / StatusNotifierItem         │  │
│  │                                   │  │
│  │ >_ 83%                            │  │
│  │                                   │  │
│  │ 5-hour     83% left               │  │
│  │ Weekly     91% left               │  │
│  │ Resets      3                     │  │
│  │ Credits     0                     │  │
│  └───────────────────────────────────┘  │
│                    ▲                    │
│                    │                    │
│            Application State            │
│                    ▲                    │
│                    │                    │
│           Provider Manager              │
│                    │                    │
│             Codex Provider              │
│                    │                    │
│          JSON-RPC transport             │
└────────────────────┼────────────────────┘
                     │
                     ▼
             codex app-server
                     │
                     ▼
               Codex backend
```

The tray layer must not communicate with Codex directly.

All provider-specific communication is isolated behind the provider layer.

This makes future provider implementations possible without changing the tray UI or application state model.

---

# 5. Architecture Principles

The application should follow these principles.

## 5.1 Provider-independent UI

The UI must consume normalized usage data.

The tray should not know details such as:

```text
account/rateLimits/read
```

Instead it receives:

```rust
UsageSnapshot
```

from a provider abstraction.

---

## 5.2 Persistent provider connection

The Codex App Server should be started once and kept alive.

Avoid:

```text
refresh
  ↓
start codex app-server
  ↓
query
  ↓
terminate
```

Use:

```text
application start
      ↓
start app-server
      ↓
keep process alive
      ↓
query periodically
      ↓
restart only if process dies
```

This reduces:

- process startup overhead
- unnecessary authentication work
- CPU usage
- refresh latency

---

## 5.3 Cached state

The tray should render data from local application state.

Provider requests update the state asynchronously.

```text
Provider
   ↓
UsageSnapshot
   ↓
State Store
   ↓
Tray Renderer
```

Opening the tray must not block while waiting for a remote request.

---

## 5.4 Multi-account ready

Even though version 0.x monitors only one Codex account, data structures should never assume there is only one account globally.

Bad:

```rust
struct AppState {
    codex_usage: UsageSnapshot
}
```

Preferred:

```rust
struct AppState {
    accounts: HashMap<AccountId, AccountState>
}
```

The first version simply contains one account.

---

# 6. Proposed Project Structure

```text
quotapulse/
│
├── Cargo.toml
├── Cargo.lock
├── README.md
├── LICENSE
│
├── assets/
│   ├── codex.svg
│   ├── status-normal.svg
│   ├── status-warning.svg
│   └── status-error.svg
│
├── config/
│   └── example.toml
│
└── src/
    ├── main.rs
    │
    ├── app/
    │   ├── mod.rs
    │   ├── state.rs
    │   ├── events.rs
    │   └── runtime.rs
    │
    ├── account/
    │   ├── mod.rs
    │   ├── model.rs
    │   └── registry.rs
    │
    ├── provider/
    │   ├── mod.rs
    │   ├── traits.rs
    │   │
    │   └── codex/
    │       ├── mod.rs
    │       ├── provider.rs
    │       ├── app_server.rs
    │       ├── rpc.rs
    │       ├── protocol.rs
    │       └── mapper.rs
    │
    ├── tray/
    │   ├── mod.rs
    │   ├── indicator.rs
    │   ├── menu.rs
    │   └── formatter.rs
    │
    ├── config/
    │   ├── mod.rs
    │   └── model.rs
    │
    ├── process/
    │   ├── mod.rs
    │   └── supervisor.rs
    │
    ├── logging/
    │   └── mod.rs
    │
    └── error.rs
```

The structure is intentionally more modular than strictly necessary for an MVP because provider abstraction and future multi-account support should be built in from the beginning.

---

# 7. Core Domain Models

## 7.1 Provider ID

```rust
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ProviderId {
    Codex,
}
```

Future:

```rust
pub enum ProviderId {
    Codex,
    ClaudeCode,
    OpenCode,
    DeepSeek,
}
```

Do not implement future providers yet.

---

## 7.2 Account ID

```rust
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AccountId(pub String);
```

For version 1:

```text
codex-default
```

can be used internally.

Later:

```text
codex-work
codex-personal
claude-personal
deepseek-dev
```

---

## 7.3 Account Definition

```rust
pub struct Account {
    pub id: AccountId,
    pub provider: ProviderId,
    pub display_name: String,
    pub enabled: bool,
}
```

Example initial account:

```text
id           = codex-default
provider     = codex
display_name = Codex
enabled      = true
```

---

# 8. Normalized Usage Model

Provider-specific payloads should be converted into a normalized application model.

```rust
pub struct UsageSnapshot {
    pub account_id: AccountId,
    pub provider: ProviderId,

    pub limits: Vec<UsageLimit>,

    pub reset_credits: Option<ResetCreditSummary>,
    pub balance: Option<CreditBalance>,

    pub fetched_at: DateTime<Utc>,
}
```

---

## 8.1 UsageLimit

```rust
pub struct UsageLimit {
    pub id: String,
    pub label: String,

    pub used_percent: f64,
    pub remaining_percent: f64,

    pub window_duration: Option<Duration>,
    pub resets_at: Option<DateTime<Utc>>,
}
```

Example:

```text
id                 = primary
label              = 5-hour
used_percent       = 17
remaining_percent  = 83
window_duration    = 5 hours
```

Second limit:

```text
id                 = secondary
label              = Weekly
used_percent       = 9
remaining_percent  = 91
```

---

# 9. Reset Credit Model

```rust
pub struct ResetCreditSummary {
    pub available_count: u32,
    pub entries: Vec<ResetCredit>,
}
```

Each reset:

```rust
pub struct ResetCredit {
    pub id: String,
    pub reset_type: Option<String>,
    pub title: Option<String>,
    pub description: Option<String>,
    pub expires_at: Option<DateTime<Utc>>,
}
```

For the MVP, the tray only needs:

```text
Resets available: 3
```

Individual reset details can be added later.

---

# 10. Provider Interface

Provider-specific implementations should follow one interface.

Conceptually:

```rust
#[async_trait]
pub trait UsageProvider: Send + Sync {
    fn provider_id(&self) -> ProviderId;

    async fn start(&mut self) -> Result<()>;

    async fn get_usage(
        &mut self,
        account: &Account,
    ) -> Result<UsageSnapshot>;

    async fn health_check(&mut self) -> Result<ProviderHealth>;

    async fn stop(&mut self) -> Result<()>;
}
```

The initial implementation is:

```text
CodexProvider
```

Later other providers can implement the same trait.

The UI therefore remains unchanged.

---

# 11. Codex Provider

The Codex provider handles:

- locating the `codex` executable
- starting `codex app-server`
- JSON-RPC initialization
- usage requests
- response parsing
- error recovery
- app-server restart

It should not contain tray logic.

---

# 12. Codex App Server Process Management

At startup:

```text
which codex
   ↓
found?
   ├── no → show "Codex CLI not found"
   └── yes
         ↓
codex app-server
         ↓
initialize JSON-RPC
         ↓
ready
```

The app-server process should run as a child process of the tray application.

Use:

```rust
tokio::process::Command
```

with:

```text
stdin  → piped
stdout → piped
stderr → captured/logged
```

---

# 13. Process Supervisor

The app-server must be monitored.

State:

```rust
pub enum ProcessStatus {
    Starting,
    Running,
    Restarting,
    Failed,
    Stopped,
}
```

Recommended restart strategy:

```text
1st failure  → restart after 1 second
2nd failure  → restart after 2 seconds
3rd failure  → restart after 5 seconds
4th failure  → restart after 10 seconds
5th+ failure → restart after 30 seconds
```

Cap:

```text
30 seconds
```

Do not restart continuously in a tight loop.

---

# 14. JSON-RPC Layer

The communication layer should be generic enough to send JSON-RPC requests.

Example internal request structure:

```rust
pub struct RpcRequest<T> {
    pub jsonrpc: &'static str,
    pub id: u64,
    pub method: String,
    pub params: T,
}
```

Response:

```rust
pub struct RpcResponse<T> {
    pub jsonrpc: String,
    pub id: u64,
    pub result: Option<T>,
    pub error: Option<RpcError>,
}
```

The request ID should increment atomically.

---

# 15. Codex Usage Request

Current Codex integration should use:

```text
account/rateLimits/read
```

The protocol implementation must be isolated under:

```text
provider/codex/protocol.rs
```

This is important because Codex App Server protocol details may evolve.

Only the Codex adapter should need changes if that happens.

The rest of the application should continue consuming:

```rust
UsageSnapshot
```

---

# 16. Usage Calculation

The normalized remaining percentage is:

```text
remaining = 100 - used
```

Clamp:

```text
0 <= remaining <= 100
```

Implementation:

```rust
fn remaining_percent(used: f64) -> f64 {
    (100.0 - used).clamp(0.0, 100.0)
}
```

---

# 17. Bottleneck Calculation

The panel indicator should show the lowest remaining quota.

Example:

```text
5-hour  = 83%
weekly  = 91%

indicator = 83%
```

Algorithm:

```rust
remaining_min = limits
    .iter()
    .map(|limit| limit.remaining_percent)
    .min(...)
```

This gives the user one useful number at a glance.

---

# 18. Tray UI

For MVP:

```text
>_ 83%
```

Clicking the indicator opens:

```text
Codex Usage

5-hour
83% left
Reset in 4h 4m

Weekly
91% left
Reset in 6d 16h

Resets available    3
Credits             0

Last updated        15:18

Refresh
Open Codex Usage
Quit
```

The tray menu should use native StatusNotifierItem menu capabilities.

No custom window is required.

---

# 19. Usage State Colors

Optional icon states:

```text
Remaining > 50%
Normal

Remaining 20–50%
Warning

Remaining < 20%
Low

Remaining = 0%
Exhausted
```

Avoid frequent animations.

A simple icon/state change is sufficient.

The threshold should later be configurable.

---

# 20. Tray Application States

Possible overall states:

```rust
pub enum TrayStatus {
    Loading,
    Healthy,
    Warning,
    Critical,
    Offline,
    Error,
}
```

Examples:

```text
>_ …
Loading

>_ 83%
Healthy

>_ 18%
Critical

>_ ?
Unable to retrieve usage
```

---

# 21. Application State

```rust
pub struct AppState {
    pub accounts: HashMap<AccountId, AccountState>,
    pub active_account: Option<AccountId>,
    pub last_global_refresh: Option<DateTime<Utc>>,
}
```

Account state:

```rust
pub struct AccountState {
    pub account: Account,

    pub usage: Option<UsageSnapshot>,

    pub status: AccountStatus,

    pub last_error: Option<String>,
}
```

---

# 22. Refresh Strategy

Recommended defaults:

```text
Automatic refresh     : every 90 seconds
Tray menu opened      : refresh if cache older than 30 seconds
Manual refresh        : immediate
App startup           : immediate
```

The application should not poll continuously.

90 seconds is more than sufficient for quota monitoring.

---

# 23. Refresh Deduplication

Avoid simultaneous requests.

Example:

```text
timer refresh
     +
manual refresh
     +
tray opened
```

must not create three concurrent usage requests.

Use either:

```text
Mutex
```

or an internal command channel.

Preferred:

```text
mpsc application event loop
```

Example events:

```rust
pub enum AppEvent {
    RefreshRequested,
    UsageUpdated(AccountId, UsageSnapshot),
    ProviderFailed(AccountId, String),
    Quit,
}
```

This keeps state mutation predictable.

---

# 24. Suggested Runtime Architecture

```text
                    ┌───────────────┐
                    │ Tray UI       │
                    └───────┬───────┘
                            │
                      AppEvent channel
                            │
                            ▼
┌───────────────┐     ┌───────────────┐
│ Refresh Timer │ ──▶ │ Event Loop    │
└───────────────┘     └───────┬───────┘
                              │
                              ▼
                      ┌───────────────┐
                      │ Account Mgr   │
                      └───────┬───────┘
                              │
                              ▼
                      ┌───────────────┐
                      │ CodexProvider │
                      └───────┬───────┘
                              │
                              ▼
                       codex app-server
```

---

# 25. Initial Configuration

Recommended file:

```text
~/.config/quotapulse/config.toml
```

Example:

```toml
refresh_interval_seconds = 90

[tray]
show_percentage = true
warning_threshold = 50
critical_threshold = 20

[[accounts]]
id = "codex-default"
provider = "codex"
display_name = "Codex"
enabled = true
```

Although only one account is supported initially, use an array from the beginning.

This avoids changing the configuration schema later.

---

# 26. Future Multi-Account Configuration

Not part of the initial implementation.

Possible future configuration:

```toml
[[accounts]]
id = "codex-personal"
provider = "codex"
display_name = "Personal"

[[accounts]]
id = "codex-work"
provider = "codex"
display_name = "Work"
```

The first release should parse the array but reject or ignore additional Codex accounts with a clear message.

Example:

```text
Multiple accounts configured.
Current version supports one active Codex account.
```

This keeps the format forward-compatible.

---

# 27. Future Provider Configuration

Architecture only.

Do not implement yet.

```toml
[[accounts]]
id = "claude-personal"
provider = "claude-code"

[[accounts]]
id = "deepseek-dev"
provider = "deepseek"
```

Future provider adapters:

```text
provider/
├── codex/
├── claude_code/
├── open_code/
└── deepseek/
```

All providers return:

```rust
UsageSnapshot
```

---

# 28. Multi-Account Strategy

The application should eventually support:

```text
Codex Personal
Codex Work
Claude Personal
DeepSeek Dev
```

Potential tray menu:

```text
AI Usage

Codex Personal        83%
Codex Work            54%
Claude Personal       92%
DeepSeek Dev          71%

Overall lowest        54%

Refresh all
Settings
Quit
```

Again, this is a future roadmap item only.

---

# 29. Authentication

For the Codex MVP, do not implement an independent login system.

The application should rely on the existing Codex CLI authentication/session.

Benefits:

- no duplicate login
- no browser token scraping
- fewer stored secrets
- reduced security surface
- consistent behavior with Codex CLI

The tray should never log authentication tokens.

---

# 30. Credential Security

Rules:

1. Do not write tokens to logs.
2. Do not copy Codex credentials into application config.
3. Do not expose full RPC payloads at normal log levels if they may contain sensitive data.
4. Future provider secrets should use a Linux secret store/keyring where possible.
5. Configuration files should contain metadata only, not raw authentication credentials.

---

# 31. Error Handling

Common errors:

## Codex CLI missing

Display:

```text
Codex CLI not found
```

Suggested tray action:

```text
Retry
```

---

## Codex not authenticated

Display:

```text
Codex authentication required
```

Possible action:

```text
Open terminal instructions
```

The initial version does not need to perform login itself.

---

## App Server failure

Display:

```text
Codex service unavailable
Retrying...
```

The process supervisor handles restart.

---

## RPC protocol error

Display:

```text
Unable to read usage
```

Log details locally.

---

## Network unavailable

Keep last successful usage.

Example:

```text
5-hour    83%
Weekly    91%

Offline
Last updated 15:18
```

Do not replace valid cached data immediately with empty data.

---

# 32. Cache Policy

The application only requires memory cache initially.

No database is necessary.

Possible state:

```text
last_successful_snapshot
last_refresh_attempt
last_error
```

Optional later:

```text
~/.cache/quotapulse/state.json
```

This could allow the last known values to appear immediately after restart.

Not required for MVP.

---

# 33. Logging

Use:

```text
tracing
```

Recommended log levels:

```text
ERROR
WARN
INFO
DEBUG
TRACE
```

Default production level:

```text
INFO
```

Example:

```text
INFO  starting QuotaPulse
INFO  starting codex app-server
INFO  Codex app-server ready
INFO  usage refreshed
WARN  usage refresh failed
INFO  restarting app-server
```

Never log access tokens.

---

# 34. Log Location

Recommended:

```text
~/.local/state/quotapulse/
```

or use systemd journal when launched as a user service.

Preferred on Fedora:

```bash
journalctl --user -u quotapulse
```

This avoids unnecessary custom log files.

---

# 35. Startup Strategy

Recommended production approach:

```text
systemd --user service
```

instead of only a desktop autostart file.

Service:

```text
~/.config/systemd/user/quotapulse.service
```

Example:

```ini
[Unit]
Description=QuotaPulse AI Usage Monitor
After=graphical-session.target

[Service]
ExecStart=%h/.local/bin/quotapulse
Restart=on-failure
RestartSec=3

[Install]
WantedBy=default.target
```

Enable:

```bash
systemctl --user enable --now quotapulse
```

Advantages:

- automatic restart
- journal integration
- simple status checks
- clean process lifecycle

---

# 36. GNOME Compatibility

Fedora Workstation uses GNOME.

GNOME may require an extension supporting StatusNotifierItem/AppIndicator icons.

Common approach:

```text
AppIndicator and KStatusNotifierItem Support
```

The application itself should use the standard StatusNotifierItem protocol.

This avoids making the application dependent on GNOME-specific APIs.

The same application can later run on environments such as:

```text
KDE Plasma
Cinnamon
XFCE
```

provided they support StatusNotifierItem/AppIndicator.

---

# 37. Packaging

Initial development:

```bash
cargo build --release
```

Binary:

```text
target/release/quotapulse
```

Install locally:

```bash
install -Dm755 \
  target/release/quotapulse \
  ~/.local/bin/quotapulse
```

---

# 38. Future Packaging

Possible distribution formats:

```text
RPM
COPR
Flatpak
GitHub Release binary
```

Recommended first distribution method:

```text
GitHub Release
```

with a statically or mostly self-contained optimized binary where practical.

Later:

```text
Fedora COPR repository
```

for easier updating.

---

# 39. Build Optimization

Release profile:

```toml
[profile.release]
opt-level = "z"
lto = true
codegen-units = 1
panic = "abort"
strip = true
```

This prioritizes smaller binary size.

If runtime performance is preferred:

```toml
opt-level = 3
```

Either option is acceptable because workload is very small.

---

# 40. Resource Targets

Recommended targets for idle application:

```text
CPU idle        ≈ 0%
Memory          < 20–30 MB preferred
Polling         60–120 seconds
Network         only during refresh
Processes       tray + persistent codex app-server
```

The tray application's own memory target should ideally be much lower than typical web-based desktop applications.

Actual app-server resource usage is controlled by Codex and should be measured separately.

---

# 41. Performance Rules

Avoid:

- continuous polling
- animation timers
- embedded browser/WebView
- heavy GUI frameworks for the MVP
- spawning Codex repeatedly
- database engines
- unnecessary background threads

Prefer:

- event-driven updates
- one persistent Codex connection
- native tray menus
- in-memory state
- async I/O

---

# 42. MVP Scope

## Included

- Rust application
- Fedora/Linux support
- System tray indicator
- Codex CLI detection
- Persistent Codex App Server
- Usage retrieval
- 5-hour limit
- Weekly limit
- Remaining percentages
- Reset timestamps/countdowns
- Available reset count
- Credit balance if exposed
- Automatic refresh
- Manual refresh
- Last updated timestamp
- Error state
- Process restart
- Single Codex account
- Config file
- systemd user service

## Not included

- Multiple active accounts
- Account switching
- Claude Code
- OpenCode
- DeepSeek
- GUI settings window
- Usage history
- Graphs
- Notifications
- Reset execution
- Browser-based authentication
- Custom desktop window

---

# 43. Version Roadmap

## v0.1 — Codex RPC Prototype

Goal:

Validate the Codex integration.

Implement:

- locate Codex CLI
- spawn `codex app-server`
- JSON-RPC initialize
- call usage endpoint
- print normalized usage to terminal

Output example:

```text
Codex
5-hour: 83% left
Weekly: 91% left
Resets: 3
```

No tray yet.

---

## v0.2 — Provider Abstraction

Implement:

- `UsageProvider`
- `CodexProvider`
- normalized data model
- account model
- application state

This version should already use:

```text
accounts: HashMap<AccountId, AccountState>
```

even though only one account exists.

---

## v0.3 — System Tray

Implement:

- StatusNotifierItem
- tray icon
- remaining quota indicator
- native menu
- refresh action
- quit action

---

## v0.4 — Background Refresh

Implement:

- Tokio timer
- automatic refresh
- refresh deduplication
- last update timestamp
- cache behavior

---

## v0.5 — Reliability

Implement:

- app-server supervisor
- restart backoff
- error state
- offline state
- graceful shutdown
- structured logging

---

## v0.6 — Configuration

Implement:

```text
~/.config/quotapulse/config.toml
```

Options:

- refresh interval
- warning threshold
- critical threshold
- display percentage
- account metadata

---

## v0.7 — Fedora Integration

Implement:

- systemd user service
- install script
- uninstall script
- GNOME setup instructions
- release binary

---

## v0.8 — UI Polish

Implement:

- improved menu formatting
- better icons
- countdown formatting
- provider/account label
- tooltip improvements

---

## v0.9 — Stability Release

Focus:

- long-running tests
- reconnect tests
- login expiration
- network disconnect
- Codex process crashes
- protocol errors

---

## v1.0 — Initial Stable Release

Scope:

```text
Codex Usage Tray
Single account
Linux
Native tray
Low resource usage
Reliable background operation
```

---

# 44. Post-1.0 Roadmap

These items are plans only.

## v1.1+

Potential:

- multiple Codex accounts
- account switching
- per-account indicator
- account aggregation

## v1.2+

Potential:

- usage notifications
- low quota alerts
- reset notifications

## v1.3+

Potential:

- usage history
- small local history database
- daily/weekly trends

## v2.x

Potential providers:

```text
Claude Code
OpenCode
DeepSeek
other coding assistants
```

Provider architecture should allow these without modifying the core UI model.

---

# 45. Multi-Provider Architecture Vision

Future:

```text
                 ┌─────────────────┐
                 │ Tray UI         │
                 └────────┬────────┘
                          │
                 Normalized Usage
                          │
                 ┌────────▼────────┐
                 │ ProviderManager │
                 └────────┬────────┘
                          │
       ┌──────────────────┼──────────────────┐
       │                  │                  │
       ▼                  ▼                  ▼
┌─────────────┐    ┌──────────────┐   ┌────────────┐
│ Codex       │    │ Claude Code  │   │ DeepSeek   │
│ Provider    │    │ Provider     │   │ Provider   │
└─────────────┘    └──────────────┘   └────────────┘
```

Each provider translates its native usage format into:

```text
UsageSnapshot
```

The tray remains provider-independent.

---

# 46. Future Multi-Account Architecture

```text
ProviderManager
│
├── CodexProvider
│   ├── codex-personal
│   └── codex-work
│
├── ClaudeProvider
│   └── claude-personal
│
└── DeepSeekProvider
    └── deepseek-dev
```

The current version should not implement this behavior, but its data model should not prevent it.

---

# 47. Testing Strategy

## Unit tests

Test:

- remaining percentage
- quota bottleneck selection
- reset countdown
- provider response mapping
- configuration parser
- threshold classification

Example:

```text
used = 17
remaining = 83
```

---

## Integration tests

Test:

- start app-server
- initialize RPC
- request usage
- parse result
- process restart

---

## Fault tests

Simulate:

- Codex process terminated
- invalid JSON
- RPC timeout
- network unavailable
- expired login
- missing Codex binary

---

# 48. Time Formatting

Examples:

```text
244 seconds
→ 4m 4s
```

```text
14,640 seconds
→ 4h 4m
```

```text
576,000 seconds
→ 6d 16h
```

UI should prefer concise formatting:

```text
Reset in 4h 4m
Reset in 6d 16h
```

---

# 49. Timeout Policy

Recommended:

```text
RPC request timeout: 10 seconds
```

If timeout occurs:

- retain previous usage
- mark data stale
- schedule normal retry
- restart app-server only if health check indicates it is unhealthy

Do not restart the server for every network timeout.

---

# 50. Stale Data Policy

Example:

```text
83% left
Last updated 15:18
```

If refresh fails:

```text
83% left
Last updated 15:18
Connection unavailable
```

After a configurable duration such as 15 minutes:

```text
83% left
Data may be outdated
```

The app should not display:

```text
0%
```

just because the latest request failed.

---

# 51. Graceful Shutdown

On Quit:

```text
Tray Quit
   ↓
stop refresh timer
   ↓
stop provider
   ↓
terminate app-server child process
   ↓
remove StatusNotifierItem
   ↓
exit
```

Handle:

```text
SIGTERM
SIGINT
```

for systemd shutdown.

---

# 52. Development Commands

Create:

```bash
cargo new quotapulse
cd quotapulse
```

Run:

```bash
cargo run
```

Check:

```bash
cargo check
```

Lint:

```bash
cargo clippy
```

Format:

```bash
cargo fmt
```

Tests:

```bash
cargo test
```

Release:

```bash
cargo build --release
```

---

# 53. Recommended Coding Guidelines

Use:

- typed errors
- small modules
- no global mutable state
- channels for cross-component events
- provider-independent models
- strict separation between transport and business logic

Avoid:

- provider-specific fields in UI
- direct D-Bus logic inside provider modules
- raw JSON manipulation throughout the application
- hardcoded user paths
- blocking I/O inside async tasks

---

# 54. Main Application Lifecycle

```text
START
  │
  ▼
Load config
  │
  ▼
Initialize logging
  │
  ▼
Initialize account registry
  │
  ▼
Initialize tray
  │
  ▼
Start Codex provider
  │
  ▼
Initialize app-server
  │
  ▼
Fetch initial usage
  │
  ▼
Update state
  │
  ▼
Update tray
  │
  ▼
Start refresh timer
  │
  ├─────────────┐
  │             │
  ▼             ▼
Refresh      User action
  │             │
  └──────┬──────┘
         ▼
     Event loop
         │
         ▼
       QUIT
```

---

# 55. Recommended MVP Tray Layout

Compact:

```text
>_ 83%
```

Menu:

```text
Codex Usage
────────────────────────
5-hour
83% left · reset in 4h 4m

Weekly
91% left · reset in 6d 16h

Resets available       3
Credits                0

Updated              15:18
────────────────────────
Refresh
Open Usage
Quit
```

This should remain the initial UI.

Avoid building a custom popup until a clear requirement appears that cannot be handled by the tray menu.

---

# 56. Optional Future Detailed Window

Only if the project later requires:

- graphs
- history
- account configuration
- account switching
- provider setup

Then add:

```text
GTK4
```

as a separate UI module.

Do not add GTK4 to the MVP.

This keeps the initial process lighter and reduces dependencies.

---

# 57. Product and Repository Naming

The application name is:

```text
QuotaPulse
```

Recommended repository and binary name:

```text
quotapulse
```

Recommended product description:

```text
QuotaPulse
AI Usage Monitor
```

QuotaPulse is intentionally provider-neutral. The name should remain unchanged as support expands from Codex to multiple accounts and additional providers.

The initial release still focuses exclusively on Codex usage monitoring, but the product identity must not expose Codex as the application name.

Provider-specific naming should only appear where it represents an actual integration, account, menu item, or data source, for example:

```text
QuotaPulse

Codex
5-hour     83% left
Weekly     91% left
Resets      3
```

Future versions may display additional providers under the same QuotaPulse application identity:

```text
QuotaPulse

Codex          83%
Claude Code    64%
OpenCode       91%
DeepSeek       72%
```

---

# 58. Key Design Decisions Summary

| Decision | Choice |
|---|---|
| Language | Rust |
| Async runtime | Tokio |
| Tray | StatusNotifierItem |
| Tray library | ksni |
| Linux IPC | zbus |
| JSON | serde / serde_json |
| GUI framework | None for MVP |
| Codex integration | Codex App Server |
| App Server lifecycle | Persistent child process |
| Refresh interval | 90 seconds default |
| Storage | Memory only |
| Authentication | Existing Codex CLI session |
| Startup | systemd user service |
| Initial accounts | 1 |
| Data model | Multi-account ready |
| Initial providers | Codex only |
| Future providers | Adapter-based |
| Database | None |
| WebView | None |

---

# 59. Recommended Implementation Priority

The most important technical risk is not the tray UI.

It is validating reliable Codex usage retrieval.

Therefore development should start in this order:

```text
1. Codex App Server connection
2. Rate limit response parsing
3. Normalized UsageSnapshot
4. Persistent process management
5. Provider abstraction
6. Tray implementation
7. Automatic refresh
8. Configuration
9. systemd integration
10. UI polish
```

Do not begin with a complex tray UI.

First prove that usage data can be retrieved consistently over a long-running process.

---

# 60. Final Recommendation

Build the initial QuotaPulse application as:

```text
Rust
+
Tokio
+
Serde
+
ksni
+
zbus
+
Codex App Server
```

with no GTK dependency.

This provides the best balance for this project between:

- low resource usage
- native Linux integration
- startup performance
- maintainability
- future multi-account support
- future multi-provider support

The first stable release should remain deliberately small:

```text
one provider
one account
one persistent Codex connection
one tray indicator
```

while the internal architecture already supports:

```text
many providers
many accounts
```

without requiring the initial MVP to implement that complexity.
