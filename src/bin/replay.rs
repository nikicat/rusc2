//! Standalone SC2 replay viewer.
//!
//! Launches the Windows SC2_x64.exe via Wine, connects to it over the
//! s2protocol websocket, and sends a `RequestStartReplay` — the documented
//! mechanism for replay playback that bypasses the Battle.net login screen.
//!
//! Usage:
//!     cargo run --release --bin replay -- <path/to/replay.SC2Replay>

use std::{
    net::TcpStream,
    process::{Child, Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};

use protobuf::Message;
use sc2_proto::sc2api::{Request, RequestStartReplay};
use tungstenite::{client::connect, protocol::WebSocket, stream::MaybeTlsStream};

static SHUTDOWN: AtomicBool = AtomicBool::new(false);

extern "C" fn on_signal(_: libc::c_int) {
    SHUTDOWN.store(true, Ordering::SeqCst);
}

fn install_signal_handler() {
    let handler = on_signal as *const () as libc::sighandler_t;
    unsafe {
        libc::signal(libc::SIGINT, handler);
        libc::signal(libc::SIGTERM, handler);
        libc::signal(libc::SIGHUP, handler);
    }
}

/// Make this process the subreaper of its descendants. Without this, when
/// SC2 self-relaunches into the engine that matches the replay (Base96883
/// → Base75689), the new wine processes get reparented to init and escape
/// our process tree. With it, every wine descendant — wineserver,
/// winedevice, the relaunched SC2_x64.exe, all of it — ends up under us,
/// so /proc/self/task/<tid>/children sees the whole subtree.
fn install_subreaper() {
    unsafe {
        libc::prctl(libc::PR_SET_CHILD_SUBREAPER, 1, 0, 0, 0);
    }
}

/// True iff any descendant in our subtree has SC2_x64.exe in its cmdline.
fn sc2_alive_in_subtree() -> bool {
    descendant_has_cmd(std::process::id(), "SC2_x64.exe")
}

fn descendant_has_cmd(pid: u32, needle: &str) -> bool {
    let Ok(tasks) = std::fs::read_dir(format!("/proc/{pid}/task")) else {
        return false;
    };
    for task in tasks.flatten() {
        let tid = task.file_name();
        let path = format!("/proc/{pid}/task/{}/children", tid.to_string_lossy());
        let Ok(children) = std::fs::read_to_string(path) else { continue };
        for tok in children.split_whitespace() {
            let Ok(child) = tok.parse::<u32>() else { continue };
            if let Ok(cmd) = std::fs::read_to_string(format!("/proc/{child}/cmdline")) {
                if cmd.contains(needle) {
                    return true;
                }
            }
            if descendant_has_cmd(child, needle) {
                return true;
            }
        }
    }
    false
}

/// Windows install root that Wine sees as `E:\Games\StarCraft II`.
const SC2_DIR: &str = "/run/media/nb/E/Games/StarCraft II";
/// SC2 base version to use as the engine. Must match the install's current
/// NGDP version — Base75689 refuses to start standalone because of the
/// "installation damaged: NGDP B96883 != Exe B75689" check. We use the
/// latest engine and let SC2 figure out the replay's data version.
const REPLAY_BASE_VERSION: &str = "96883";

type WS = WebSocket<MaybeTlsStream<TcpStream>>;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let replay_path = std::env::args().nth(1).ok_or_else(|| {
        eprintln!("usage: replay <path/to/file.SC2Replay>");
        std::io::Error::new(std::io::ErrorKind::InvalidInput, "missing replay path")
    })?;

    // Translate the Linux path to a Wine-visible one. /run/media/nb/E -> Z:\run\media\nb\E
    // (drive Z: is wine's unix root). Battle.net's E: also points there but we use Z:
    // to avoid depending on the dosdevices/e: symlink existing.
    let wine_path = linux_to_wine_path(&replay_path);

    let port = pick_free_port();
    println!("[replay] launching SC2 Base{} on port {} for {}", REPLAY_BASE_VERSION, port, replay_path);

    install_signal_handler();
    install_subreaper();
    let _sc2 = spawn_sc2(port)?;

    let mut ws = wait_for_websocket(port, Duration::from_secs(30))?;
    println!("[replay] connected; sending RequestStartReplay");

    let mut req = Request::new();
    let sr: &mut RequestStartReplay = req.mut_start_replay();
    sr.set_replay_path(wine_path);
    sr.set_realtime(true);
    sr.set_observed_player_id(0);
    let mut iface = sc2_proto::sc2api::InterfaceOptions::new();
    iface.set_raw(true);
    iface.set_score(true);
    sr.set_options(iface);
    send(&mut ws, &req)?;
    // SC2 self-relaunches into the engine matching the replay and the new
    // instance has no API server (port 6119 returns 404 on /sc2api). The
    // original ws is useless after this; subreaper + /proc-walk for liveness
    // from here on.
    drop(ws);

    // SC2 disappears briefly between the original engine dying and the
    // matching engine starting. Require several consecutive empty checks
    // before deciding the user closed the window.
    println!("[replay] replay loaded — Ctrl+C or close the window to exit");
    const GRACE_SECS: u32 = 15;
    let mut absent_for = 0;
    while !SHUTDOWN.load(Ordering::SeqCst) {
        thread::sleep(Duration::from_secs(1));
        if sc2_alive_in_subtree() {
            absent_for = 0;
        } else {
            absent_for += 1;
            if absent_for >= GRACE_SECS {
                println!("[replay] sc2 window closed");
                break;
            }
        }
    }
    println!("[replay] tearing down wine prefix");
    let _ = Command::new("wineserver")
        .arg("-k")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    while sc2_alive_in_subtree() {
        thread::sleep(Duration::from_millis(250));
    }
    println!("[replay] sc2 exited");
    Ok(())
}

fn spawn_sc2(port: u16) -> std::io::Result<Child> {
    let exe = format!("{}/Versions/Base{}/SC2_x64.exe", SC2_DIR, REPLAY_BASE_VERSION);
    let cwd = format!("{}/Support64", SC2_DIR);
    Command::new("wine")
        .current_dir(cwd)
        .arg(exe)
        .args([
            "-listen", "127.0.0.1",
            "-port",   &port.to_string(),
            "-displayMode", "0",
            "-windowwidth", "1920",
            "-windowheight", "1080",
            "-LocaleIdData", "enUS",
            "-LocaleIdAssets", "enUS",
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
}

fn wait_for_websocket(port: u16, timeout: Duration) -> Result<WS, Box<dyn std::error::Error>> {
    let url = format!("ws://127.0.0.1:{}/sc2api", port);
    let deadline = Instant::now() + timeout;
    loop {
        match connect(&url) {
            Ok((ws, _)) => return Ok(ws),
            Err(_) if Instant::now() < deadline => thread::sleep(Duration::from_millis(500)),
            Err(e) => return Err(Box::new(e)),
        }
    }
}

fn send(ws: &mut WS, req: &Request) -> Result<(), Box<dyn std::error::Error>> {
    let bytes = req.write_to_bytes()?;
    ws.write_message(tungstenite::Message::Binary(bytes))?;
    // We don't need to inspect the response for this use case, but read one
    // so the socket buffer doesn't back up.
    let _ = ws.read_message();
    Ok(())
}

fn pick_free_port() -> u16 {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.local_addr().unwrap().port()
}

fn linux_to_wine_path(p: &str) -> String {
    let abs = std::fs::canonicalize(p).map(|p| p.to_string_lossy().into_owned()).unwrap_or_else(|_| p.into());
    // /run/media/nb/E/.../file -> Z:\run\media\nb\E\...\file
    let with_drive = format!("Z:{}", abs);
    with_drive.replace('/', "\\")
}
