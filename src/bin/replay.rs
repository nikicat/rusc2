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
    thread,
    time::{Duration, Instant},
};

use protobuf::Message;
use sc2_proto::sc2api::{Request, RequestStartReplay};
use tungstenite::{client::connect, protocol::WebSocket, stream::MaybeTlsStream};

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

    // SC2 ignores stdin and runs until the user quits the window. Block here
    // forever so the child stays alive and our process owns it.
    println!("[replay] replay loaded — close the SC2 window to exit");
    thread::sleep(Duration::from_secs(60 * 60 * 12));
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
