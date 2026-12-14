//! Only fetch public version metadata. Opening a download is a user gesture.
//! Keep transport and validation independent so tests never require a server.
use semver::Version;
use serde::Deserialize;
use std::{
    ffi::c_void,
    ptr::{null, null_mut},
    time::{Duration, Instant},
};
use windows_sys::{Win32::Networking::WinHttp::*, core::w};

const MAX_BYTES: usize = 8192;

#[derive(Default, Debug, Clone, PartialEq, Eq)]
pub enum State {
    #[default]
    Idle,
    Checking,
    Current,
    Available(Version),
    Unavailable,
}

#[derive(Deserialize)]
struct Manifest {
    version: String,
    #[serde(rename = "installerPath")]
    path: String,
}

fn path(version: &Version) -> String {
    format!("/downloads/ReLauncher_{version}_x64-setup.exe")
}
pub fn download(version: &Version) -> String {
    format!("https://relauncher.reflect.ba{}", path(version))
}

fn evaluate(bytes: &[u8], current: &Version) -> Option<State> {
    if bytes.len() > MAX_BYTES {
        return None;
    }
    let info: Manifest = serde_json::from_slice(bytes).ok()?;
    let version = Version::parse(&info.version).ok()?;
    // Accept stable releases only. Derive the entire path from a numeric version,
    // so the feed cannot inject a different host, parameters or a local path.
    if !version.pre.is_empty() || !version.build.is_empty() || info.path != path(&version) {
        return None;
    }
    Some(if &version > current {
        State::Available(version)
    } else {
        State::Current
    })
}

struct Handle(*mut c_void);
impl Handle {
    fn new(raw: *mut c_void) -> Option<Self> {
        if raw.is_null() { None } else { Some(Self(raw)) }
    }
}
impl Drop for Handle {
    fn drop(&mut self) {
        // Each non-null handle comes from WinHTTP and is owned by this worker.
        unsafe {
            WinHttpCloseHandle(self.0);
        }
    }
}

fn fetch() -> Option<Vec<u8>> {
    let start = Instant::now();
    // Synchronous mode on a dedicated worker. All pointers refer to static
    // UTF-16 strings or live, sized stack buffers until the call returns.
    unsafe {
        let session = Handle::new(WinHttpOpen(
            w!("ReLauncher"),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            null(),
            null(),
            0,
        ))?;
        if WinHttpSetTimeouts(session.0, 3000, 3500, 3500, 4000) == 0 {
            return None;
        }
        let host = Handle::new(WinHttpConnect(
            session.0,
            w!("relauncher.reflect.ba"),
            INTERNET_DEFAULT_HTTPS_PORT,
            0,
        ))?;
        let req = Handle::new(WinHttpOpenRequest(
            host.0,
            w!("GET"),
            w!("/version/version.json"),
            null(),
            null(),
            null(),
            WINHTTP_FLAG_SECURE | WINHTTP_FLAG_REFRESH,
        ))?;
        let disabled =
            WINHTTP_DISABLE_REDIRECTS | WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_AUTHENTICATION;
        if WinHttpSetOption(
            req.0,
            WINHTTP_OPTION_DISABLE_FEATURE,
            (&raw const disabled).cast(),
            size_of::<u32>() as u32,
        ) == 0
            || WinHttpSendRequest(req.0, null(), 0, null(), 0, 0, 0) == 0
            || WinHttpReceiveResponse(req.0, null_mut()) == 0
        {
            return None;
        }
        let mut status = 0u32;
        let mut len = size_of::<u32>() as u32;
        if WinHttpQueryHeaders(
            req.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            null(),
            (&raw mut status).cast(),
            &mut len,
            null_mut(),
        ) == 0
            || status != 200
        {
            return None;
        }
        let mut data = Vec::new();
        let mut buf = [0u8; 1024];
        while start.elapsed() < Duration::from_secs(15) {
            let mut n = 0;
            if WinHttpReadData(req.0, buf.as_mut_ptr().cast(), buf.len() as u32, &mut n) == 0
                || data.len() + n as usize > MAX_BYTES
            {
                return None;
            }
            if n == 0 {
                return Some(data);
            }
            data.extend_from_slice(&buf[..n as usize]);
        }
        None
    }
}

pub fn check() -> State {
    let current = Version::parse(env!("CARGO_PKG_VERSION")).expect("Cargo version");
    fetch()
        .and_then(|b| evaluate(&b, &current))
        .unwrap_or(State::Unavailable)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn evaluate_version(v: &str) -> Option<State> {
        let data = serde_json::json!({"version":v,"installerPath":format!("/downloads/ReLauncher_{v}_x64-setup.exe")});
        evaluate(&serde_json::to_vec(&data).unwrap(), &Version::new(1, 2, 3))
    }
    #[test]
    fn version_order_is_numeric_and_not_equal() {
        for old in ["1.0.10", "1.2.3", "0.20.99"] {
            assert_eq!(evaluate_version(old), Some(State::Current))
        }
        for new in ["1.2.4", "1.10.0", "2.0.0"] {
            let version = Version::parse(new).unwrap();
            assert_eq!(
                download(&version),
                format!("https://relauncher.reflect.ba/downloads/ReLauncher_{new}_x64-setup.exe")
            );
            assert_eq!(evaluate_version(new), Some(State::Available(version)));
        }
    }
    #[test]
    fn invalid_manifests_are_rejected() {
        for v in [
            "1.2",
            "latest",
            "2.0.0-beta",
            "1.0.0+build",
            "1.0.00",
            "2.3.4/..",
        ] {
            assert_eq!(evaluate_version(v), None)
        }
        let installed = Version::new(1, 0, 0);
        for path in [
            "https://example.org/payload.exe",
            "//example.org/file",
            "/downloads/../file.exe",
            "/downloads/ReLauncher_2.1.0_x64-setup.exe",
            "/downloads/ReLauncher_2.0.0_x64-setup.exe?extra",
        ] {
            let data = serde_json::json!({"version":"2.0.0","installerPath":path});
            assert_eq!(
                evaluate(&serde_json::to_vec(&data).unwrap(), &installed),
                None
            );
        }
        for bad in ["", "{}", "<html>Not found</html>", r#"{"version":"1.0.2"}"#] {
            assert_eq!(evaluate(bad.as_bytes(), &installed), None);
        }
        let mut long =
            br#"{"version":"2.0.0","installerPath":"/downloads/ReLauncher_2.0.0_x64-setup.exe"}"#
                .to_vec();
        long.resize(MAX_BYTES + 1, b' ');
        assert_eq!(evaluate(&long, &installed), None)
    }
}
