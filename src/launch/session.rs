//! One local, single-client pipe, created by the non-elevated launcher. The
//! elevated child connects once and never listens. Both peers verify the
//! kernel-reported PID against a live process handle before transferring data.
//! After initialization only IDs in the frozen admin catalog are accepted.
use super::{Plan, shell_open, wide};
use crate::model::{Action, Config, MAX_BYTES, new_id};
use serde::{Serialize, de::DeserializeOwned};
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::ptr::{null, null_mut};
use std::sync::{
    Mutex,
    atomic::{AtomicU64, Ordering},
};
use std::time::{Duration, Instant};
use windows_sys::Win32::{
    Foundation::{
        DuplicateHandle, ERROR_PIPE_CONNECTED, ERROR_PIPE_LISTENING, INVALID_HANDLE_VALUE,
        WAIT_TIMEOUT,
    },
    Security::{
        EqualSid, GetTokenInformation, SECURITY_MAX_SID_SIZE, TOKEN_ELEVATION, TOKEN_QUERY,
        TOKEN_USER, TokenElevation, TokenSessionId, TokenUser,
    },
    Storage::FileSystem::{
        FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX, SECURITY_IDENTIFICATION,
    },
    System::{Pipes::*, Threading::*},
};

const MODE: &str = "--admin-session";
static SESSION: Mutex<Option<Session>> = Mutex::new(None);
static GENERATION: AtomicU64 = AtomicU64::new(0);

struct Session {
    channel: File,
    process: OwnedHandle,
    catalog: Config,
    generation: u64,
}

fn alive(process: &OwnedHandle) -> bool {
    unsafe { WaitForSingleObject(process.as_raw_handle(), 0) == WAIT_TIMEOUT }
}

pub fn elevated() -> bool {
    SESSION.try_lock().is_ok_and(|s| {
        s.as_ref()
            .is_some_and(|s| s.generation == GENERATION.load(Ordering::SeqCst) && alive(&s.process))
    })
}

pub fn revoke() {
    GENERATION.fetch_add(1, Ordering::SeqCst);
    // Do not block a UI frame behind a UAC prompt. An in-progress request
    // checks the generation before sending and destroys its session on return.
    if let Ok(mut slot) = SESSION.try_lock() {
        *slot = None;
    }
}

fn pipe_name(pid: u32, id: &str) -> String {
    format!(r"\\.\pipe\ReLauncher-{pid}-{id}")
}

fn server(name: &str) -> io::Result<File> {
    // One instance, local machine only, non-inheritable. The originating
    // user's default security descriptor applies to the server handle.
    let handle = unsafe {
        CreateNamedPipeW(
            wide(name).as_ptr(),
            PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE,
            PIPE_TYPE_BYTE | PIPE_NOWAIT | PIPE_REJECT_REMOTE_CLIENTS,
            1,
            65536,
            65536,
            0,
            null(),
        )
    };
    if handle == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    Ok(unsafe { File::from_raw_handle(handle) })
}

fn accept(pipe: &File, expected: &OwnedHandle) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if Instant::now() >= deadline || !alive(expected) {
            return Err("Administrator helper did not connect.".into());
        }
        if unsafe { ConnectNamedPipe(pipe.as_raw_handle(), null_mut()) } != 0 {
            break;
        }
        match io::Error::last_os_error().raw_os_error().map(|n| n as u32) {
            Some(ERROR_PIPE_CONNECTED) => break,
            Some(ERROR_PIPE_LISTENING) => std::thread::sleep(Duration::from_millis(15)),
            _ => return Err("Cannot connect to administrator helper.".into()),
        }
    }
    let mut pid = 0;
    let valid = unsafe {
        GetNamedPipeClientProcessId(pipe.as_raw_handle(), &mut pid) != 0
            && pid != 0
            && pid == GetProcessId(expected.as_raw_handle())
            && SetNamedPipeHandleState(pipe.as_raw_handle(), &PIPE_WAIT, null(), null()) != 0
    };
    if !valid || !alive(expected) {
        return Err("Administrator helper identity check failed.".into());
    }
    Ok(())
}

fn send<T: Serialize>(pipe: &mut File, value: &T) -> io::Result<()> {
    let data = serde_json::to_vec(value)?;
    if data.len() > MAX_BYTES {
        return Err(io::ErrorKind::InvalidData.into());
    }
    pipe.write_all(&(data.len() as u32).to_le_bytes())?;
    pipe.write_all(&data)
}

fn receive<T: DeserializeOwned>(pipe: &mut File) -> io::Result<T> {
    let mut len = [0u8; 4];
    pipe.read_exact(&mut len)?;
    let len = u32::from_le_bytes(len) as usize;
    if len == 0 || len > MAX_BYTES {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut data = vec![0; len];
    pipe.read_exact(&mut data)?;
    Ok(serde_json::from_slice(&data)?)
}

fn snapshot(cfg: &Config) -> Config {
    let mut snapshot = cfg.clone();
    snapshot.actions.retain(|a| a.enabled && cfg.is_admin(a));
    for action in &mut snapshot.actions {
        action.pinned = false;
    }
    snapshot
}

fn start(catalog: Config, generation: u64) -> Result<Session, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let pid = std::process::id();
    let id = new_id();
    let mut channel = server(&pipe_name(pid, &id)).map_err(|e| e.to_string())?;
    let process = shell_open(
        exe.to_str().ok_or("Invalid application path.")?,
        &format!("{MODE} {pid} {id}"),
        "",
        true,
    )?
    .ok_or("Administrator helper unavailable.")?;
    accept(&channel, &process)?;
    send(&mut channel, &catalog).map_err(|_| "Cannot initialize administrator session.")?;
    if !receive::<bool>(&mut channel).unwrap_or_default() {
        return Err("Administrator session rejected the catalog.".into());
    }
    Ok(Session {
        channel,
        process,
        catalog,
        generation,
    })
}

type Reply = Result<Option<usize>, String>;

pub(super) fn dispatch(cfg: &Config, a: &Action) -> Result<Option<OwnedHandle>, String> {
    let generation = GENERATION.load(Ordering::SeqCst);
    let mut slot = SESSION
        .try_lock()
        .map_err(|_| "An administrator request is already in progress.")?;
    cfg.validate()?;
    if !a.enabled || !cfg.is_admin(a) || !cfg.actions.contains(a) {
        return Err("Choose an enabled administrator action from the current catalog.".into());
    }
    let catalog = snapshot(cfg);
    let mut session = match slot.take() {
        Some(s) if s.catalog == catalog && s.generation == generation && alive(&s.process) => s,
        _ => start(catalog, generation)?,
    };
    if generation != GENERATION.load(Ordering::SeqCst) {
        return Err("Administrator session revoked.".into());
    }
    let reply: Reply = send(&mut session.channel, &a.id)
        .and_then(|_| receive(&mut session.channel))
        .map_err(|_| "Administrator helper disconnected. Run again to request permission.")?;
    *slot = Some(session);
    drop(slot);
    if generation != GENERATION.load(Ordering::SeqCst)
        && let Ok(mut slot) = SESSION.try_lock()
        && slot.as_ref().is_some_and(|s| s.generation == generation)
    {
        *slot = None;
    }
    // Only the authenticated child sends these handles, duplicated into this
    // process with wait and limited query rights. Never grant process control.
    Ok(reply?.map(|h| unsafe { OwnedHandle::from_raw_handle(h as _) }))
}

fn elevated_token() -> bool {
    unsafe {
        let mut token = null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return false;
        }
        let token = OwnedHandle::from_raw_handle(token);
        let mut status = TOKEN_ELEVATION::default();
        let mut len = 0;
        GetTokenInformation(
            token.as_raw_handle(),
            TokenElevation,
            (&mut status as *mut TOKEN_ELEVATION).cast(),
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut len,
        ) != 0
            && status.TokenIsElevated != 0
    }
}

// Do not accept an over-the-shoulder elevation using another account, or an
// instance in a different Windows session. Both split tokens share these IDs.
#[repr(C)]
struct UserBuffer {
    user: TOKEN_USER,
    sid: [u8; SECURITY_MAX_SID_SIZE as usize],
}

fn account(process: *mut std::ffi::c_void) -> Option<(u32, Box<UserBuffer>)> {
    let mut session = 0u32;
    // TOKEN_USER points inside its caller-supplied buffer. Keep that buffer
    // stable on the heap until EqualSid returns.
    let mut user = Box::new(UserBuffer {
        user: TOKEN_USER::default(),
        sid: [0; SECURITY_MAX_SID_SIZE as usize],
    });
    unsafe {
        let mut token = null_mut();
        if OpenProcessToken(process, TOKEN_QUERY, &mut token) == 0 {
            return None;
        }
        let token = OwnedHandle::from_raw_handle(token);
        let mut len = 0;
        if GetTokenInformation(
            token.as_raw_handle(),
            TokenSessionId,
            (&mut session as *mut u32).cast(),
            size_of::<u32>() as u32,
            &mut len,
        ) == 0
            || GetTokenInformation(
                token.as_raw_handle(),
                TokenUser,
                (&mut *user as *mut UserBuffer).cast(),
                size_of::<UserBuffer>() as u32,
                &mut len,
            ) == 0
        {
            return None;
        }
    }
    Some((session, user))
}

fn parent_process(pid: u32) -> Option<OwnedHandle> {
    if pid == std::process::id() || pid == 0 {
        return None;
    }
    unsafe {
        let process = OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_DUP_HANDLE | PROCESS_SYNCHRONIZE,
            0,
            pid,
        );
        if process.is_null() {
            return None;
        }
        let parent = OwnedHandle::from_raw_handle(process);
        let mut image = vec![0u16; 32768];
        let mut len = image.len() as u32;
        if QueryFullProcessImageNameW(process, 0, image.as_mut_ptr(), &mut len) == 0 {
            return None;
        }
        let path = String::from_utf16(&image[..len as usize]).ok()?;
        if std::env::current_exe().ok()? != std::path::Path::new(&path) || !alive(&parent) {
            return None;
        }
        let (session, user) = account(GetCurrentProcess())?;
        let (other, peer) = account(process)?;
        if session != other || EqualSid(user.user.User.Sid, peer.user.User.Sid) == 0 {
            return None;
        }
        Some(parent)
    }
}

fn connect(pid: u32, id: &str, parent: &OwnedHandle) -> Option<File> {
    if id.len() != 16 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    // OpenOptionsExt adds SECURITY_SQOS_PRESENT. The unelevated endpoint
    // may identify, but may never impersonate, this elevated peer.
    let channel = OpenOptions::new()
        .read(true)
        .write(true)
        .security_qos_flags(SECURITY_IDENTIFICATION)
        .open(pipe_name(pid, id))
        .ok()?;
    let mut actual = 0;
    if unsafe { GetNamedPipeServerProcessId(channel.as_raw_handle(), &mut actual) } == 0
        || actual != pid
        || !alive(parent)
    {
        return None;
    }
    Some(channel)
}

fn selected<'a>(cfg: &'a Config, id: &str) -> Result<&'a Action, String> {
    cfg.actions
        .iter()
        .find(|a| a.id == id && a.enabled && cfg.is_admin(a))
        .ok_or_else(|| "Action unavailable in this administrator session.".into())
}

fn execute(cfg: &Config, id: &str, parent: &OwnedHandle) -> Reply {
    let a = selected(cfg, id)?;
    let plan = Plan::new(cfg, a)?;
    if !alive(parent) {
        return Err("Launcher closed.".into());
    }
    let Some(child) = plan.start()? else {
        return Ok(None);
    };
    let mut target = null_mut();
    let duplicated = unsafe {
        DuplicateHandle(
            GetCurrentProcess(),
            child.as_raw_handle(),
            parent.as_raw_handle(),
            &mut target,
            PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION,
            0,
            0,
        )
    };
    // A shell handler may deny duplication after it has already launched.
    Ok((duplicated != 0).then_some(target as usize))
}

fn serve(pid: u32, id: &str) -> Option<()> {
    if !elevated_token() {
        return None;
    }
    let parent = parent_process(pid)?;
    let mut channel = connect(pid, id, &parent)?;
    // The channel normally closes on exit. Also watch the actual process in
    // case a third party duplicates a pipe handle or a handler stalls.
    let owner = parent.try_clone().ok()?;
    std::thread::Builder::new()
        .name("owner".into())
        .spawn(move || {
            unsafe {
                WaitForSingleObject(owner.as_raw_handle(), INFINITE);
            }
            std::process::exit(0);
        })
        .ok()?;
    let catalog: Config = receive(&mut channel).ok()?;
    catalog.validate().ok()?;
    if catalog != snapshot(&catalog) {
        return None;
    }
    send(&mut channel, &true).ok()?;
    while let Ok(id) = receive::<String>(&mut channel) {
        if !alive(&parent) {
            break;
        }
        send(&mut channel, &execute(&catalog, &id, &parent)).ok()?;
    }
    Some(())
}

/// Invoke before single-instance checks, configuration loading or GUI startup.
pub fn helper_mode() -> Option<i32> {
    let mut args = std::env::args_os().skip(1);
    if args.next()? != MODE {
        return None;
    }
    let ok = (|| {
        let pid = args.next()?.to_str()?.parse().ok()?;
        let id = args.next()?;
        if args.next().is_some() {
            return None;
        }
        serve(pid, id.to_str()?)
    })();
    Some(if ok.is_some() { 0 } else { 1 })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::{Command, Stdio};

    #[test]
    fn snapshot_allows_only_enabled_elevated_ids() {
        let mut cfg = Config::default();
        cfg.shells[0].run_as_admin = true;
        let allowed = snapshot(&cfg);
        assert!(selected(&allowed, "cmd").is_ok());
        assert!(selected(&allowed, "explorer").is_err());
        assert!(selected(&allowed, "unknown").is_err());
        cfg.actions[0].enabled = false;
        assert!(selected(&snapshot(&cfg), "cmd").is_err());
        assert!(selected(&allowed, "cmd").is_ok());
        let mut forged = allowed.actions[0].clone();
        forged.target = "echo rejected".into();
        assert!(dispatch(&cfg, &forged).is_err());
    }

    #[test]
    fn pipe_enforces_size_bound_and_unique_instance() {
        let name = pipe_name(std::process::id(), &new_id());
        let _first = server(&name).unwrap();
        assert!(server(&name).is_err());
        let mut file = tempfile::tempfile().unwrap();
        file.write_all(&u32::MAX.to_le_bytes()).unwrap();
        std::io::Seek::rewind(&mut file).unwrap();
        assert!(receive::<Config>(&mut file).is_err());
    }

    // This non-elevated fixture never dispatches, even if a test is run as admin.
    #[test]
    fn pipe_child() {
        let Ok(value) = std::env::var("RELAUNCHER_TEST_PIPE") else {
            return;
        };
        let (pid, id) = value.split_once('-').unwrap();
        let pid = pid.parse().unwrap();
        let parent = parent_process(pid).unwrap();
        // Even a server with the right name must be rejected when it belongs
        // to the wrong process.
        let fake_id = new_id();
        let _wrong = server(&pipe_name(pid, &fake_id)).unwrap();
        assert!(connect(pid, &fake_id, &parent).is_none());
        let mut pipe = connect(pid, id, &parent).unwrap();
        let config: Config = receive(&mut pipe).unwrap();
        config.validate().unwrap();
        for _ in 0..2 {
            let id: String = receive(&mut pipe).unwrap();
            send(&mut pipe, &selected(&config, &id).is_ok()).unwrap();
        }
        assert!(receive::<String>(&mut pipe).is_err());
    }

    #[test]
    fn local_peer_identity_and_disconnect_without_elevation() {
        let pid = std::process::id();
        let id = new_id();
        let mut pipe = server(&pipe_name(pid, &id)).unwrap();
        let child = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "launch::session::tests::pipe_child"])
            .env("RELAUNCHER_TEST_PIPE", format!("{pid}-{id}"))
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        let child: OwnedHandle = child.into();
        accept(&pipe, &child).unwrap();
        send(&mut pipe, &snapshot(&Config::default())).unwrap();
        send(&mut pipe, &"cmd-admin").unwrap();
        assert!(receive::<bool>(&mut pipe).unwrap());
        send(&mut pipe, &"not-on-list").unwrap();
        assert!(!receive::<bool>(&mut pipe).unwrap());
        drop(pipe);
        let mut code = 0;
        unsafe {
            assert_eq!(WaitForSingleObject(child.as_raw_handle(), 8000), 0);
            assert_ne!(GetExitCodeProcess(child.as_raw_handle(), &mut code), 0);
        }
        assert_eq!(code, 0);
    }
}
