//! Opt-in checks against an installed official CLI, never a user's Codex history.
//! No turn/start, tool call, sign-in or model generation is needed.
use std::env;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use codex_platform::{AppServerConfig, AppServerConnection, CodexHome};
use codex_protocol::{
    ClientInfo, HistorySortDirection, InitializeCapabilities, ThreadReadParams,
    ThreadResumeInitialTurnsPageParams, ThreadResumeParams, ThreadSetNameParams, ThreadStartParams,
    ThreadStartResponse,
};
use serde_json::json;

type SmokeResult<T = ()> = Result<T, Box<dyn Error>>;

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        // Only remove the unique directory that this test successfully created.
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn create_private_dir(path: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        fs::DirBuilder::new().mode(0o700).create(path)
    }
    #[cfg(not(unix))]
    fs::create_dir(path)
}

fn launch(config: &AppServerConfig) -> SmokeResult<AppServerConnection> {
    let server = AppServerConnection::spawn(config.clone())?;
    server.initialize_with_capabilities(
        ClientInfo {
            name: "codex-rs".into(),
            title: Some("codexRS release check".into()),
            version: env!("CARGO_PKG_VERSION").into(),
        },
        Some(InitializeCapabilities {
            experimental_api: true,
            ..Default::default()
        }),
    )?;
    Ok(server)
}

fn round_trip(workspace: bool) -> SmokeResult {
    let binary = PathBuf::from(env::var_os("CODEX_RS_CODEX_BIN").ok_or(
        "Set CODEX_RS_CODEX_BIN to the full path of the native official Codex executable",
    )?);
    if !binary.is_absolute() || !binary.is_file() {
        return Err("CODEX_RS_CODEX_BIN must name an existing absolute file".into());
    }

    let stamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let path = env::temp_dir().join(format!(
        "codexrs-restore-{}-{workspace}-{stamp}",
        std::process::id()
    ));
    create_private_dir(&path)?;
    let root = Scratch(path);
    let home = root.0.join("codex");
    let cwd = root.0.join("project");
    create_private_dir(&home)?;
    create_private_dir(&cwd)?;
    let config = AppServerConfig::new(binary, CodexHome::resolve(Some(home))?);

    let mut original = launch(&config)?;
    assert!(original.list_threads_state_db_only(1)?.data.is_empty());
    let start = ThreadStartParams {
        cwd: Some(cwd.to_string_lossy().into_owned()),
        sandbox: Some("read-only".into()),
        ephemeral: Some(false),
        history_mode: Some("paginated".into()),
        ..Default::default()
    };
    eprintln!("Creating a read-only test thread");
    let started: ThreadStartResponse = if workspace {
        original.start_thread(start)?
    } else {
        // No environment access. This isolates local metadata persistence from
        // the ability to launch a workspace sandbox on this machine.
        let mut params = serde_json::to_value(start)?;
        params["environments"] = json!([]);
        original.request("thread/start", params)?
    };
    let id = started.thread.id;
    assert!(!id.is_empty());
    let name = "Smoke · восстановление";
    original.set_thread_name(ThreadSetNameParams {
        thread_id: id.clone(),
        name: name.into(),
    })?;
    original.shutdown()?;

    eprintln!("Reopening stored metadata in a new app-server process");
    let mut reopened = launch(&config)?;
    // Empty threads may not appear in the interactive list until a first turn.
    let restored = reopened.read_thread(ThreadReadParams {
        thread_id: id.clone(),
        include_turns: false,
    })?;
    assert_eq!(restored.thread.id, id);
    assert_eq!(restored.thread.name.as_deref(), Some(name));
    if workspace {
        eprintln!("Resuming the local workspace");
        let resumed = reopened.resume_thread(ThreadResumeParams {
            thread_id: id.clone(),
            exclude_turns: Some(true),
            initial_turns_page: Some(ThreadResumeInitialTurnsPageParams {
                cursor: None,
                limit: 1,
                sort_direction: HistorySortDirection::Desc,
                items_view: Some("summary".into()),
            }),
        })?;
        assert_eq!(resumed.thread.id, id);
    }
    reopened.shutdown()?;
    Ok(())
}

#[test]
#[ignore = "requires a native Codex CLI with environment-free thread support"]
fn cold_read_after_app_server_restart() -> SmokeResult {
    round_trip(false)
}

#[test]
#[ignore = "requires a native Codex CLI and functioning local workspace sandbox"]
fn resume_workspace_after_app_server_restart() -> SmokeResult {
    round_trip(true)
}
