use std::collections::HashMap;
use std::env;
use std::ffi::{OsStr, OsString};
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::process::{Command as StdCommand, Stdio};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use clap::{Parser, Subcommand};
use libc::{self, c_int};
use procfs::process::{all_processes, Process};
use rand::{distributions::Alphanumeric, thread_rng, Rng};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use thiserror::Error;
use tracing::{debug, error, info};
use tracing_subscriber::EnvFilter;

use dota_machine_rpc_client::{RpcClient, RpcClientError};
use hello_world_addon_manager::{AddonError, AddonManager};

const CLIENT_START_TIMEOUT: Duration = Duration::from_secs(30);
const CLIENT_POLL_INTERVAL: Duration = Duration::from_millis(500);
const STEAM_SILENCE_ENV: &[(&str, &str)] = &[
    ("STEAM_QUIET", "1"),
    ("PRESSURE_VESSEL_LOG", "0"),
    ("PRESSURE_VESSEL_WRAP_DEBUG", "0"),
    ("PRESSURE_VESSEL_VERBOSE", "0"),
    ("PROTON_LOG", "0"),
];

#[derive(Debug, Error)]
enum CliError {
    #[error(transparent)]
    Rpc(#[from] RpcClientError),
    #[error(transparent)]
    Addon(#[from] AddonError),
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error("component '{0}' is already running")]
    AlreadyRunning(String),
    #[error("failed to detect running Dota client within the expected time window")]
    ClientStartTimeout,
    #[error("failed to launch {component}: {reason}")]
    LaunchFailed { component: String, reason: String },
}

#[derive(Parser, Debug)]
#[command(about = "Dota Machine Gym control surface", author, version)]
struct Cli {
    /// Base URL for the RPC server
    #[arg(long, default_value = "http://127.0.0.1:5000")]
    server: String,

    /// Request timeout in seconds for RPC calls
    #[arg(long, default_value_t = 2.0)]
    timeout: f64,

    /// Emit debug logging
    #[arg(long)]
    debug: bool,

    /// Python interpreter used for agent commands (defaults to $PYTHON_BIN or python3)
    #[arg(long = "python")]
    python_bin: Option<PathBuf>,

    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand, Debug)]
enum Command {
    /// Manage the RPC server lifecycle
    Server {
        #[command(subcommand)]
        action: ServerCommand,
    },
    /// Launch or stop the Dota 2 client
    Client {
        #[command(subcommand)]
        action: ClientCommand,
    },
    /// Inspect dmctl controller logs
    Logs {
        #[arg(long)]
        follow: bool,
    },
    /// Inspect the latest state snapshot
    State {
        #[command(subcommand)]
        action: StateCommand,
    },
    /// Enqueue or drain commands
    Queue {
        #[command(subcommand)]
        action: QueueCommand,
    },
    /// Manage the reference reinforcement-learning agent
    Agent {
        #[command(subcommand)]
        action: AgentCommand,
    },
}

#[derive(Subcommand, Debug)]
enum ServerCommand {
    /// Run the RPC server as a background job
    Start {
        /// Override listen address (defaults to RPC_LISTEN_ADDR or 0.0.0.0:5000)
        #[arg(long, value_name = "ADDR")]
        listen: Option<SocketAddr>,
    },
    /// Gracefully stop the RPC server
    Stop,
    /// Show whether the server process is running
    Status,
    /// Print or follow server logs
    Logs {
        /// Continuously stream appended log output
        #[arg(long)]
        follow: bool,
    },
    /// Probe /healthz on an existing server instance
    Health,
}

#[derive(Subcommand, Debug)]
enum ClientCommand {
    /// Launch Dota 2 with the custom addon in the background
    Start {
        /// Addon folder name inside dota_addons (defaults to hello_world)
        #[arg(long)]
        addon: Option<String>,
        /// Explicit Steam library path (default ~/.local/share/Steam)
        #[arg(long = "steam-path")]
        steam_path: Option<PathBuf>,
        /// Skip killing existing Dota processes before launch
        #[arg(long = "no-kill")]
        no_kill: bool,
    },
    /// Terminate the running Dota 2 client
    Stop,
    /// Show whether Dota 2 is running under dmctl supervision
    Status,
    /// Print or follow client log notes (PID tracking, launches)
    Logs {
        #[arg(long)]
        follow: bool,
    },
    /// Install an addon directory into the Dota installation
    Install {
        #[arg(long, default_value = "addon_manager/hello_world")]
        source: PathBuf,
        #[arg(long)]
        name: Option<String>,
        #[arg(long)]
        no_backup: bool,
        #[arg(long = "steam-path")]
        steam_path: Option<PathBuf>,
    },
    /// List addon directories installed in the Dota package
    List {
        #[arg(long = "steam-path")]
        steam_path: Option<PathBuf>,
        #[arg(long)]
        full: bool,
    },
    /// Uninstall an addon from the Dota installation
    Uninstall {
        addon: String,
        #[arg(long = "steam-path")]
        steam_path: Option<PathBuf>,
    },
    /// Print resolved Steam, Dota, and addon directories
    Paths {
        #[arg(long = "steam-path")]
        steam_path: Option<PathBuf>,
    },
}

#[derive(Subcommand, Debug)]
enum StateCommand {
    /// Fetch and print the latest state JSON
    Latest {
        #[arg(long)]
        pretty: bool,
    },
}

#[derive(Subcommand, Debug)]
enum QueueCommand {
    /// Drain pending commands from the queue
    Drain {
        #[arg(long)]
        limit: Option<usize>,
        #[arg(long)]
        pretty: bool,
    },
    /// Push a command payload (pass JSON or @file.json)
    Push { payload: String },
}

#[derive(Subcommand, Debug)]
enum AgentCommand {
    /// Launch the PPO trainer as a background job
    Start {
        #[arg(long, default_value_t = 10_000)]
        timesteps: u32,
        #[arg(long, default_value = "dmg_ppo")]
        checkpoint: String,
        #[arg(long, default_value_t = 1)]
        verbose: u8,
    },
    /// Stop the trainer process if it is running
    Stop,
    /// Show whether the trainer is running
    Status,
    /// Print or follow trainer logs
    Logs {
        #[arg(long)]
        follow: bool,
    },
}

#[derive(Copy, Clone, Debug)]
enum ManagedComponent {
    Server,
    Client,
    Agent,
}

impl ManagedComponent {
    fn as_str(self) -> &'static str {
        match self {
            ManagedComponent::Server => "server",
            ManagedComponent::Client => "client",
            ManagedComponent::Agent => "agent",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct TrackedProcess {
    pid: i32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    start_time: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    exe: Option<PathBuf>,
}

impl TrackedProcess {
    fn new(pid: i32) -> Self {
        Self {
            pid,
            start_time: None,
            exe: None,
        }
    }

    fn with_metadata(pid: i32, start_time: Option<u64>, exe: Option<PathBuf>) -> Self {
        Self {
            pid,
            start_time,
            exe: exe.map(canonicalize_path),
        }
    }

    fn matches(&self, live: &LiveProcessInfo) -> bool {
        if self.pid != live.pid {
            return false;
        }
        if let Some(expected) = &self.exe {
            match &live.exe {
                Some(actual) if paths_equal(expected, actual) => {}
                Some(_) | None => return false,
            }
        }
        if let Some(expected_start) = self.start_time {
            match live.start_time {
                Some(actual_start) if actual_start == expected_start => {}
                Some(_) | None => return false,
            }
        }
        true
    }
}

#[derive(Debug)]
struct LiveProcessInfo {
    pid: i32,
    start_time: Option<u64>,
    exe: Option<PathBuf>,
}

fn canonicalize_path(path: PathBuf) -> PathBuf {
    fs::canonicalize(&path).unwrap_or(path)
}

fn paths_equal(a: &Path, b: &Path) -> bool {
    a == b
        || match (fs::canonicalize(a), fs::canonicalize(b)) {
            (Ok(left), Ok(right)) => left == right,
            _ => false,
        }
}

fn read_live_info(pid: i32) -> Option<LiveProcessInfo> {
    let process = Process::new(pid).ok()?;
    let exe = process.exe().ok().map(canonicalize_path);
    let start_time = process.stat().ok().map(|stat| stat.starttime as u64);
    Some(LiveProcessInfo {
        pid,
        start_time,
        exe,
    })
}

fn tracked_from_pid(pid: i32) -> TrackedProcess {
    read_live_info(pid)
        .map(|info| TrackedProcess::with_metadata(info.pid, info.start_time, info.exe))
        .unwrap_or_else(|| TrackedProcess::new(pid))
}

fn tracked_running(process: &TrackedProcess) -> bool {
    read_live_info(process.pid)
        .map(|live| process.matches(&live))
        .unwrap_or(false)
}

fn proc_error_to_io(err: procfs::ProcError) -> io::Error {
    match err {
        procfs::ProcError::Io(inner, _) => inner,
        other => io::Error::new(io::ErrorKind::Other, other.to_string()),
    }
}

fn process_has_session(process: &Process, expected: &str) -> Result<bool, procfs::ProcError> {
    let env = process.environ()?;
    let key = OsString::from("D2CTL_SESSION");
    Ok(env
        .get(&key)
        .map(|value| value == OsStr::new(expected))
        .unwrap_or(false))
}

fn should_track_process(
    process: &Process,
    exe: &Path,
    canonical_root: &Path,
    session_token: Option<&str>,
) -> bool {
    if let Some(token) = session_token {
        match process_has_session(process, token) {
            Ok(true) => return true,
            Ok(false) => return false,
            Err(err) => {
                debug!(pid = process.pid(), error = %err, "failed to read process environment");
                return false;
            }
        }
    }

    exe.starts_with(canonical_root)
}

fn generate_session_token() -> String {
    let mut rng = thread_rng();
    let suffix: String = std::iter::repeat_with(|| rng.sample(Alphanumeric))
        .take(24)
        .map(char::from)
        .collect();
    format!("dmctl-{}", suffix)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct ProcessRecord {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pids: Vec<i32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    processes: Vec<TrackedProcess>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    managed_root: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    session_token: Option<String>,
    command: Vec<String>,
    started_at: u64,
}

#[tokio::main]
async fn main() -> Result<(), CliError> {
    let Cli {
        server,
        timeout,
        debug,
        python_bin,
        command,
    } = Cli::parse();

    init_logging(debug);

    match command {
        Command::Server { action } => match action {
            ServerCommand::Start { listen } => start_server(listen)?,
            ServerCommand::Stop => {
                stop_managed(ManagedComponent::Server)?;
            }
            ServerCommand::Status => status_managed(ManagedComponent::Server)?,
            ServerCommand::Logs { follow } => show_logs(ManagedComponent::Server, follow)?,
            ServerCommand::Health => {
                let client = build_client(&server, timeout)?;
                client.healthz().await?;
                info!("healthz probe succeeded");
            }
        },
        Command::Client { action } => match action {
            ClientCommand::Start {
                addon,
                steam_path,
                no_kill,
            } => start_client(addon, steam_path, no_kill)?,
            ClientCommand::Stop => stop_client()?,
            ClientCommand::Status => status_managed(ManagedComponent::Client)?,
            ClientCommand::Logs { follow } => show_logs(ManagedComponent::Client, follow)?,
            ClientCommand::Install {
                source,
                name,
                no_backup,
                steam_path,
            } => client_install(source, name, no_backup, steam_path)?,
            ClientCommand::List { steam_path, full } => client_list(steam_path, full)?,
            ClientCommand::Uninstall { addon, steam_path } => {
                client_uninstall(&addon, steam_path)?;
            }
            ClientCommand::Paths { steam_path } => client_paths(steam_path)?,
        },
        Command::Logs { follow } => {
            show_controller_logs(follow)?;
        }
        Command::State { action } => {
            let client = build_client(&server, timeout)?;
            match action {
                StateCommand::Latest { pretty } => {
                    let state = client.latest_state().await?;
                    print_json(&state, pretty);
                }
            }
        }
        Command::Queue { action } => {
            let client = build_client(&server, timeout)?;
            match action {
                QueueCommand::Drain { limit, pretty } => {
                    let commands = client.drain_commands(limit).await?;
                    print_json(&Value::from(commands), pretty);
                }
                QueueCommand::Push { payload } => {
                    let command = load_payload(&payload)?;
                    client.enqueue_command(&command).await?;
                    info!("payload enqueued");
                }
            }
        }
        Command::Agent { action } => match action {
            AgentCommand::Start {
                timesteps,
                checkpoint,
                verbose,
            } => start_agent(
                python_bin.as_ref(),
                &server,
                timesteps,
                &checkpoint,
                verbose,
            )?,
            AgentCommand::Stop => {
                stop_managed(ManagedComponent::Agent)?;
            }
            AgentCommand::Status => status_managed(ManagedComponent::Agent)?,
            AgentCommand::Logs { follow } => show_logs(ManagedComponent::Agent, follow)?,
        },
    }

    Ok(())
}

fn init_logging(debug: bool) {
    let level = if debug { "debug" } else { "info" };
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(level));
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_target(false)
        .try_init();
}

fn build_client(server: &str, timeout_secs: f64) -> Result<RpcClient, RpcClientError> {
    let timeout = Duration::from_secs_f64(timeout_secs.max(0.1));
    RpcClient::builder()
        .base_url(server)
        .timeout(timeout)
        .user_agent("dmctl")
        .build()
}

fn load_payload(input: &str) -> Result<Value, CliError> {
    if let Some(path) = input.strip_prefix('@') {
        let path = PathBuf::from(path);
        let contents = fs::read_to_string(&path)?;
        match serde_json::from_str(&contents) {
            Ok(value) => Ok(value),
            Err(err) => {
                error!(path = %path.display(), error = %err, "failed to parse JSON payload");
                Err(err.into())
            }
        }
    } else {
        Ok(serde_json::from_str(input)?)
    }
}

fn print_json(value: &Value, pretty: bool) {
    if pretty {
        match serde_json::to_string_pretty(value) {
            Ok(text) => println!("{}", text),
            Err(_) => println!("{}", value),
        }
    } else {
        println!("{}", value);
    }
}

fn start_server(listen: Option<SocketAddr>) -> Result<(), CliError> {
    let mut envs = Vec::new();
    if let Some(addr) = listen {
        envs.push(("RPC_LISTEN_ADDR".to_string(), addr.to_string()));
    } else if env::var("RPC_LISTEN_ADDR").is_err() {
        envs.push(("RPC_LISTEN_ADDR".to_string(), "127.0.0.1:5000".to_string()));
    }
    if env::var("RUST_LOG").is_err() {
        envs.push(("RUST_LOG".to_string(), "info".to_string()));
    }
    start_subprocess(
        ManagedComponent::Server,
        "cargo",
        vec![
            "run".into(),
            "-p".into(),
            "dota-machine-gym-server".into(),
            "--".into(),
            "--stdio".into(),
        ],
        envs,
    )
}

fn start_client(
    addon: Option<String>,
    steam_path: Option<PathBuf>,
    no_kill: bool,
) -> Result<(), CliError> {
    clear_tracked_component(ManagedComponent::Client, !no_kill)?;
    ensure_startable(ManagedComponent::Client)?;
    let session_token = generate_session_token();
    let addon_name = addon.unwrap_or_else(|| "hello_world".to_string());
    let manager = AddonManager::new(steam_path)?;
    let addon_path = manager.addons_path().join(&addon_name);
    if !addon_path.exists() {
        return Err(AddonError::AddonMissing(addon_path).into());
    }

    let command = vec![
        "steam".into(),
        "-applaunch".into(),
        "570".into(),
        "-console".into(),
        "-dev".into(),
        "-novid".into(),
        format!("+dota_launch_custom_game {} dota", addon_name),
    ];
    let command_repr = command.join(" ");
    append_log(
        ManagedComponent::Client,
        &format!("launch request: {}", command_repr),
    )?;

    let mut log_file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(log_path(ManagedComponent::Client)?)?;
    writeln!(
        log_file,
        "[{}] ==== client launch ====",
        current_timestamp()
    )?;
    log_file.flush()?;
    let stdout = log_file.try_clone()?;
    let stderr = log_file;

    let mut steam = StdCommand::new(&command[0]);
    steam.args(command.iter().skip(1));
    for (key, value) in STEAM_SILENCE_ENV {
        steam.env(key, value);
    }
    steam.env("D2CTL_COMPONENT", "client");
    steam.env("D2CTL_SESSION", &session_token);
    steam.stdout(Stdio::from(stdout));
    steam.stderr(Stdio::from(stderr));

    let _child = steam.spawn()?;

    let dota_processes = match wait_for_client_processes(
        manager.dota_path(),
        CLIENT_START_TIMEOUT,
        Some(&session_token),
    ) {
        Ok(processes) => processes,
        Err(CliError::ClientStartTimeout) => {
            append_log(
                ManagedComponent::Client,
                "launch timed out while waiting for Dota processes",
            )?;
            Vec::new()
        }
        Err(err) => return Err(err),
    };

    if dota_processes.is_empty() {
        clear_record(ManagedComponent::Client)?;
        println!("Client launch command issued (no PIDs reported)");
        return Ok(());
    }

    let record = ProcessRecord {
        pids: dota_processes.iter().map(|proc| proc.pid).collect(),
        processes: dota_processes.clone(),
        managed_root: Some(manager.dota_path().to_path_buf()),
        session_token: Some(session_token.clone()),
        command,
        started_at: current_timestamp(),
    };
    write_record(ManagedComponent::Client, &record)?;
    append_log(
        ManagedComponent::Client,
        &format!(
            "launched addon '{}' (tracked pids: {:?})",
            addon_name, record.pids
        ),
    )?;

    println!(
        "Started client (pids {:?}) – use 'dmctl client stop' to terminate",
        record.pids
    );
    Ok(())
}

fn stop_client() -> Result<(), CliError> {
    stop_managed(ManagedComponent::Client)?;
    Ok(())
}

fn start_agent(
    python_override: Option<&PathBuf>,
    server: &str,
    timesteps: u32,
    checkpoint: &str,
    verbose: u8,
) -> Result<(), CliError> {
    ensure_startable(ManagedComponent::Agent)?;
    let python = resolve_python_path(python_override)?;
    let python_string = python.display().to_string();
    let args = vec![
        "dota_machine_gym/train.py".into(),
        "--server".into(),
        server.to_string(),
        "--timesteps".into(),
        timesteps.to_string(),
        "--checkpoint".into(),
        checkpoint.to_string(),
        "--verbose".into(),
        verbose.to_string(),
    ];
    let envs = vec![("PYTHONUNBUFFERED".to_string(), "1".to_string())];
    start_subprocess(ManagedComponent::Agent, &python_string, args, envs)
}

fn resolve_python_path(override_path: Option<&PathBuf>) -> Result<PathBuf, CliError> {
    if let Some(explicit) = override_path {
        return Ok(explicit.clone());
    }
    if let Ok(from_env) = env::var("PYTHON_BIN") {
        if !from_env.trim().is_empty() {
            return Ok(PathBuf::from(from_env));
        }
    }
    Ok(PathBuf::from("python3"))
}

fn client_install(
    source: PathBuf,
    name: Option<String>,
    no_backup: bool,
    steam_path: Option<PathBuf>,
) -> Result<(), CliError> {
    let manager = AddonManager::new(steam_path)?;
    let destination = manager.install(source, name, !no_backup)?;
    info!(path = %destination.display(), "addon installed");
    Ok(())
}

fn client_list(steam_path: Option<PathBuf>, full: bool) -> Result<(), CliError> {
    let manager = AddonManager::new(steam_path)?;
    let addons = manager.list()?;
    if addons.is_empty() {
        println!("No addons found under {}", manager.addons_path().display());
        return Ok(());
    }

    if full {
        for addon in addons {
            println!("{}", addon.display());
        }
    } else {
        for addon in addons {
            if let Some(name) = addon.file_name() {
                println!("{}", name.to_string_lossy());
            } else {
                println!("{}", addon.display());
            }
        }
    }

    Ok(())
}

fn client_uninstall(addon: &str, steam_path: Option<PathBuf>) -> Result<(), CliError> {
    let manager = AddonManager::new(steam_path)?;
    manager.uninstall(addon)?;
    info!(addon = %addon, "addon removed");
    Ok(())
}

fn client_paths(steam_path: Option<PathBuf>) -> Result<(), CliError> {
    let manager = AddonManager::new(steam_path)?;
    println!("Steam:  {}", manager.steam_path().display());
    println!("Dota:   {}", manager.dota_path().display());
    println!("Addons: {}", manager.addons_path().display());
    Ok(())
}

fn wait_for_client_processes(
    dota_root: &Path,
    timeout: Duration,
    session_token: Option<&str>,
) -> Result<Vec<TrackedProcess>, CliError> {
    const MIN_OBSERVE: Duration = Duration::from_secs(2);
    const STABLE_WINDOW: Duration = Duration::from_millis(800);

    let start = Instant::now();
    let mut aggregate: HashMap<i32, TrackedProcess> = HashMap::new();
    let mut last_growth = Instant::now();
    loop {
        let processes = locate_client_processes(dota_root, session_token)?;
        let mut grew = false;
        for process in processes {
            if aggregate.insert(process.pid, process.clone()).is_none() {
                grew = true;
            }
        }
        if grew {
            last_growth = Instant::now();
        }

        if !aggregate.is_empty()
            && (start.elapsed() >= MIN_OBSERVE || last_growth.elapsed() >= STABLE_WINDOW)
        {
            let mut collected: Vec<TrackedProcess> = aggregate.values().cloned().collect();
            collected.sort_by_key(|process| process.pid);
            return Ok(collected);
        }
        if start.elapsed() >= timeout {
            if aggregate.is_empty() {
                return Err(CliError::ClientStartTimeout);
            }
            let mut collected: Vec<TrackedProcess> = aggregate.values().cloned().collect();
            collected.sort_by_key(|process| process.pid);
            return Ok(collected);
        }
        thread::sleep(CLIENT_POLL_INTERVAL);
    }
}

fn locate_client_processes(
    dota_root: &Path,
    session_token: Option<&str>,
) -> Result<Vec<TrackedProcess>, CliError> {
    let canonical_root = canonicalize_path(dota_root.to_path_buf());
    let mut matches = Vec::new();
    let processes = all_processes().map_err(proc_error_to_io)?;

    for process_result in processes {
        let process = match process_result {
            Ok(process) => process,
            Err(_) => continue,
        };
        let exe = match process.exe() {
            Ok(path) => canonicalize_path(path),
            Err(_) => continue,
        };
        if !should_track_process(&process, &exe, &canonical_root, session_token) {
            continue;
        }
        let start_time = process.stat().ok().map(|stat| stat.starttime as u64);
        debug!(pid = process.pid(), exe = %exe.display(), "detected Dota executable");
        matches.push(TrackedProcess::with_metadata(
            process.pid(),
            start_time,
            Some(exe),
        ));
    }

    Ok(matches)
}

fn ensure_storage() -> Result<PathBuf, CliError> {
    let root = env::current_dir()?.join(".dmctl");
    fs::create_dir_all(root.join("logs"))?;
    Ok(root)
}

fn record_path(component: ManagedComponent) -> Result<PathBuf, CliError> {
    Ok(ensure_storage()?.join(format!("{}.json", component.as_str())))
}

fn log_path(component: ManagedComponent) -> Result<PathBuf, CliError> {
    Ok(ensure_storage()?
        .join("logs")
        .join(format!("{}.log", component.as_str())))
}

fn normalize_record(record: &ProcessRecord) -> ProcessRecord {
    let mut normalized = record.clone();
    if normalized.processes.is_empty() && !normalized.pids.is_empty() {
        normalized.processes = normalized
            .pids
            .iter()
            .copied()
            .map(TrackedProcess::new)
            .collect();
    }
    if normalized.pids.len() != normalized.processes.len() || normalized.pids.is_empty() {
        normalized.pids = normalized
            .processes
            .iter()
            .map(|process| process.pid)
            .collect();
    }
    normalized
}

fn write_record(component: ManagedComponent, record: &ProcessRecord) -> Result<(), CliError> {
    let normalized = normalize_record(record);
    let data = serde_json::to_vec_pretty(&normalized)?;
    fs::write(record_path(component)?, data)?;
    Ok(())
}

fn load_record(component: ManagedComponent) -> Result<Option<ProcessRecord>, CliError> {
    let path = record_path(component)?;
    match fs::read_to_string(path) {
        Ok(contents) => {
            let record: ProcessRecord = serde_json::from_str(&contents)?;
            Ok(Some(normalize_record(&record)))
        }
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(err.into()),
    }
}

fn clear_record(component: ManagedComponent) -> Result<(), CliError> {
    let path = record_path(component)?;
    match fs::remove_file(path) {
        Ok(_) => Ok(()),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(err.into()),
    }
}

fn clear_tracked_component(component: ManagedComponent, allow_kill: bool) -> Result<(), CliError> {
    if let Some(record) = load_record(component)? {
        let running: Vec<&TrackedProcess> = record
            .processes
            .iter()
            .filter(|process| tracked_running(process))
            .collect();

        if running.is_empty() {
            clear_record(component)?;
            return Ok(());
        }

        if !allow_kill {
            return Err(CliError::AlreadyRunning(component.as_str().to_string()));
        }

        kill_tracked(&record.processes)?;
        let pids: Vec<i32> = running.iter().map(|process| process.pid).collect();
        append_log(
            component,
            &format!(
                "terminated tracked {} processes {:?}",
                component.as_str(),
                pids
            ),
        )?;
        clear_record(component)?;
    }

    Ok(())
}

fn current_timestamp() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_else(|_| Duration::from_secs(0))
        .as_secs()
}

fn ensure_startable(component: ManagedComponent) -> Result<(), CliError> {
    if let Some(record) = load_record(component)? {
        if record
            .processes
            .iter()
            .any(|process| tracked_running(process))
        {
            return Err(CliError::AlreadyRunning(component.as_str().to_string()));
        }
        clear_record(component)?;
    }
    Ok(())
}

fn start_subprocess(
    component: ManagedComponent,
    program: &str,
    args: Vec<String>,
    envs: Vec<(String, String)>,
) -> Result<(), CliError> {
    ensure_startable(component)?;

    let log_path = log_path(component)?;
    let log_path_display = log_path.display().to_string();
    let mut log_file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_path)?;
    writeln!(
        log_file,
        "[{}] ==== {} start ====",
        current_timestamp(),
        component.as_str()
    )?;
    let stdout = log_file.try_clone()?;
    let stderr = log_file;

    let mut cmd = StdCommand::new(program);
    cmd.args(args.iter());
    for (key, value) in envs {
        cmd.env(key, value);
    }
    cmd.stdout(Stdio::from(stdout));
    cmd.stderr(Stdio::from(stderr));

    let mut child = cmd.spawn()?;
    let tracked = tracked_from_pid(child.id() as i32);
    let command_repr: Vec<String> = std::iter::once(program.to_string())
        .chain(args.clone().into_iter())
        .collect();
    let mut record = ProcessRecord {
        pids: vec![tracked.pid],
        processes: vec![tracked.clone()],
        managed_root: None,
        session_token: None,
        command: command_repr.clone(),
        started_at: current_timestamp(),
    };
    write_record(component, &record)?;

    thread::sleep(Duration::from_millis(150));
    if let Some(status) = child.try_wait()? {
        let reason = match status.code() {
            Some(code) => format!("exit status {code}"),
            None => "terminated by signal".to_string(),
        };
        let mut log_file = OpenOptions::new().append(true).open(&log_path)?;
        writeln!(
            log_file,
            "[{}] launch failed: {reason}",
            current_timestamp()
        )?;
        let context_line = fs::read_to_string(&log_path).ok().and_then(|contents| {
            let mut iter = contents.lines().rev();
            let mut skipped_self = false;
            while let Some(line) = iter.next() {
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                if !skipped_self {
                    skipped_self = true;
                    continue;
                }
                return Some(trimmed.to_string());
            }
            None
        });
        let reason_detail = context_line
            .map(|line| format!("{reason} — last log line: {line}"))
            .unwrap_or(reason.clone());
        append_log(
            component,
            &format!(
                "launch failed for {} ({reason_detail})",
                command_repr.join(" ")
            ),
        )?;
        clear_record(component)?;
        return Err(CliError::LaunchFailed {
            component: component.as_str().to_string(),
            reason: format!("{reason_detail} (see {log_path_display})"),
        });
    }

    if let Some(refreshed) = read_live_info(record.pids[0])
        .map(|info| TrackedProcess::with_metadata(info.pid, info.start_time, info.exe))
    {
        record.pids = vec![refreshed.pid];
        record.processes = vec![refreshed];
        write_record(component, &record)?;
    }

    println!(
        "Started {} (pid {})",
        component.as_str(),
        record.pids.first().copied().unwrap_or_default()
    );
    Ok(())
}

fn stop_managed(component: ManagedComponent) -> Result<Option<ProcessRecord>, CliError> {
    match load_record(component)? {
        Some(record) => {
            kill_tracked(&record.processes)?;
            append_log(
                component,
                &format!(
                    "stopped (pids {:?})",
                    record
                        .processes
                        .iter()
                        .map(|proc| proc.pid)
                        .collect::<Vec<_>>()
                ),
            )?;
            clear_record(component)?;
            println!("Stopped {}", component.as_str());
            Ok(Some(record))
        }
        None => {
            println!("{} not running", component.as_str());
            Ok(None)
        }
    }
}

fn status_managed(component: ManagedComponent) -> Result<(), CliError> {
    match load_record(component)? {
        Some(record) => {
            let running: Vec<i32> = record
                .processes
                .iter()
                .filter(|process| tracked_running(process))
                .map(|process| process.pid)
                .collect();
            if running.is_empty() {
                println!(
                    "{}: stopped (last tracked pids {:?})",
                    component.as_str(),
                    record
                        .processes
                        .iter()
                        .map(|process| process.pid)
                        .collect::<Vec<_>>()
                );
            } else {
                println!("{}: running (pids {:?})", component.as_str(), running);
            }
            println!("  command: {}", record.command.join(" "));
            println!("  started_at (unix): {}", record.started_at);
        }
        None => {
            println!("{}: not running", component.as_str());
        }
    }
    Ok(())
}

enum LogFilter {
    Passthrough,
    Agent(AgentLogFilter),
}

impl LogFilter {
    fn new(component: ManagedComponent) -> Self {
        match component {
            ManagedComponent::Agent => LogFilter::Agent(AgentLogFilter::new()),
            _ => LogFilter::Passthrough,
        }
    }

    fn push_line(&mut self, line: &str) -> Option<String> {
        match self {
            LogFilter::Passthrough => Some(line.to_string()),
            LogFilter::Agent(filter) => filter.push_line(line),
        }
    }

    fn flush_pending(&mut self) -> Option<String> {
        match self {
            LogFilter::Passthrough => None,
            LogFilter::Agent(filter) => filter.flush_pending(),
        }
    }
}

struct AgentLogFilter {
    pending_wrappers: Vec<String>,
    wrappers_flushed: bool,
    seen_training: bool,
}

impl AgentLogFilter {
    fn new() -> Self {
        Self {
            pending_wrappers: Vec::new(),
            wrappers_flushed: false,
            seen_training: false,
        }
    }

    fn push_line(&mut self, line: &str) -> Option<String> {
        let trimmed = line.trim_end_matches(['\r', '\n']);

        if trimmed.is_empty() {
            if self.seen_training {
                return Some(line.to_string());
            }
            if !self.wrappers_flushed {
                self.pending_wrappers.push(line.to_string());
            }
            return None;
        }

        if Self::is_wrapper_line(trimmed) {
            if !self.seen_training && !self.wrappers_flushed {
                self.pending_wrappers.push(line.to_string());
            }
            return None;
        }

        self.seen_training = true;
        self.wrappers_flushed = true;
        self.pending_wrappers.clear();
        Some(line.to_string())
    }

    fn flush_pending(&mut self) -> Option<String> {
        if self.seen_training || self.wrappers_flushed || self.pending_wrappers.is_empty() {
            return None;
        }
        self.wrappers_flushed = true;
        Some(self.pending_wrappers.drain(..).collect())
    }

    fn is_wrapper_line(line: &str) -> bool {
        let trimmed = line.trim_start();
        if !trimmed.starts_with('[') {
            return false;
        }

        let mut chars = trimmed.chars();
        chars.next(); // Skip '['
        let mut saw_digit = false;
        while let Some(ch) = chars.next() {
            if ch.is_ascii_digit() {
                saw_digit = true;
                continue;
            }
            return ch == ']' && saw_digit;
        }
        false
    }
}

fn show_logs(component: ManagedComponent, follow: bool) -> Result<(), CliError> {
    let path = log_path(component)?;
    if !path.exists() {
        println!("No logs recorded for {} yet", component.as_str());
        return Ok(());
    }

    let file = File::open(&path)?;
    let mut reader = BufReader::new(file);
    let mut filter = LogFilter::new(component);
    let mut line = String::new();

    loop {
        line.clear();
        let bytes = reader.read_line(&mut line)?;
        if bytes == 0 {
            if let Some(pending) = filter.flush_pending() {
                print!("{}", pending);
                io::stdout().flush()?;
            }
            if !follow {
                break;
            }
            thread::sleep(Duration::from_millis(200));
            continue;
        }

        if let Some(output) = filter.push_line(&line) {
            print!("{}", output);
            io::stdout().flush()?;
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agent_filter_drops_wrappers_once_training_appears() {
        let mut filter = AgentLogFilter::new();

        assert!(filter.push_line("[123] ==== agent start ====\n").is_none());
        assert_eq!(
            Some("Using cpu device\n".to_string()),
            filter.push_line("Using cpu device\n")
        );
        assert!(filter.push_line("[124] ==== agent start ====\n").is_none());
        assert_eq!(Some("\n".to_string()), filter.push_line("\n"));
    }

    #[test]
    fn agent_filter_flushes_wrappers_when_no_training_data() {
        let mut filter = AgentLogFilter::new();

        assert!(filter.push_line("[123] ==== agent start ====\n").is_none());
        assert!(filter.push_line("\n").is_none());

        let flushed = filter.flush_pending().expect("expected wrapper output");
        assert_eq!("[123] ==== agent start ====\n\n", flushed);
        assert!(filter.flush_pending().is_none());
    }
}

fn append_log(component: ManagedComponent, message: &str) -> Result<(), CliError> {
    append_controller_log(&format!("[{}] {}", component.as_str(), message))
}

fn controller_log_path() -> Result<PathBuf, CliError> {
    Ok(ensure_storage()?.join("logs").join("dmctl.log"))
}

fn append_controller_log(message: &str) -> Result<(), CliError> {
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(controller_log_path()?)?;
    writeln!(file, "[{}] {}", current_timestamp(), message)?;
    Ok(())
}

fn show_controller_logs(follow: bool) -> Result<(), CliError> {
    let path = controller_log_path()?;
    if !path.exists() {
        println!("No controller logs captured yet");
        return Ok(());
    }

    let mut file = File::open(&path)?;
    if !follow {
        let mut contents = String::new();
        file.read_to_string(&mut contents)?;
        print!("{}", contents);
        return Ok(());
    }

    let mut contents = String::new();
    file.read_to_string(&mut contents)?;
    print!("{}", contents);
    io::stdout().flush()?;

    let mut file = File::open(&path)?;
    file.seek(SeekFrom::End(0))?;
    loop {
        let mut buffer = Vec::with_capacity(1024);
        buffer.resize(1024, 0);
        let bytes = file.read(&mut buffer)?;
        if bytes > 0 {
            print!("{}", String::from_utf8_lossy(&buffer[..bytes]));
            io::stdout().flush()?;
        } else {
            thread::sleep(Duration::from_millis(200));
        }
    }
}

fn send_signal(pid: i32, sig: c_int) -> io::Result<()> {
    let res = unsafe { libc::kill(pid, sig) };
    if res == 0 {
        Ok(())
    } else {
        let err = io::Error::last_os_error();
        if err.kind() == io::ErrorKind::NotFound {
            Ok(())
        } else {
            Err(err)
        }
    }
}

/// Terminates all provided `TrackedProcess` instances, handling multiple
/// processes in a single call.
///
/// Each instance receives a graceful `SIGTERM`. The function waits up to
/// **20 × 100 ms** (2 s) for that specific process to exit. If it remains
/// alive after the timeout, a `SIGKILL` is dispatched to force termination.
fn kill_tracked(processes: &[TrackedProcess]) -> Result<(), CliError> {
    if processes.is_empty() {
        return Ok(());
    }

    for process in processes {
        if tracked_running(process) {
            // Graceful termination
            let _ = send_signal(process.pid, libc::SIGTERM);
            // Wait a short period for the process to exit gracefully.
            for _ in 0..20 {
                if !tracked_running(process) {
                    break;
                }
                thread::sleep(Duration::from_millis(100));
            }
            // Force kill if it didn't exit.
            if tracked_running(process) {
                let _ = send_signal(process.pid, libc::SIGKILL);
            }
        }
    }

    Ok(())
}
