//! Facepunch's RakNet.dll through its C exports, as `Facepunch.Network.Raknet.Native` P/Invokes
//! them. Bool returns are C++ `bool` (only `al` is set), hence `u8`.

use std::ffi::{CStr, CString, c_char, c_void};
use std::sync::OnceLock;

use libloading::Library;

type Nw = *mut c_void;

struct Api {
    _lib: Library,
    create: unsafe extern "C" fn() -> Nw,
    close: unsafe extern "C" fn(Nw),
    start_client: unsafe extern "C" fn(Nw, *const c_char, i32, i32, i32, i32) -> i32,
    start_server: unsafe extern "C" fn(Nw, *const c_char, i32, i32) -> i32,
    last_startup_error: unsafe extern "C" fn(Nw) -> *const c_char,
    receive: unsafe extern "C" fn(Nw) -> u8,
    rcv_guid: unsafe extern "C" fn(Nw) -> u64,
    rcv_raw_data: unsafe extern "C" fn(Nw) -> *const u8,
    rcv_length_bits: unsafe extern "C" fn(Nw) -> i32,
    snd_start: unsafe extern "C" fn(Nw),
    snd_write_bytes: unsafe extern "C" fn(Nw, *const u8, i32),
    snd_send: unsafe extern "C" fn(Nw, u64, i32, i32, i32) -> u32,
    close_connection: unsafe extern "C" fn(Nw, u64),
    get_guid: unsafe extern "C" fn(Nw) -> u64,
    get_last_ping: unsafe extern "C" fn(Nw, u64) -> i32,
}

fn load() -> Result<Api, String> {
    let path = std::env::var_os("RSF_RAKNET_DLL").ok_or(
        "RSF_RAKNET_DLL is not set: point it at Facepunch's RakNet.dll, e.g. \
         C:\\rust-builds\\staging-25675327\\RustDedicated_Data\\Plugins\\x86_64\\RakNet.dll",
    )?;
    // SAFETY: loading runs only the DLL's static initialisers (it imports just WS2_32 and
    // KERNEL32); no export is called before `Library::new` returns.
    let lib = unsafe { Library::new(&path) }.map_err(|e| format!("loading {path:?}: {e}"))?;
    macro_rules! sym {
        ($name:literal) => {
            // SAFETY: the signature matches the export's use in Facepunch's Native.cs (and its
            // disassembly); the pointer stays valid because `Api` keeps `lib` alive forever.
            *unsafe { lib.get(concat!($name, "\0").as_bytes()) }
                .map_err(|e| format!("{}: {e}", $name))?
        };
    }
    Ok(Api {
        create: sym!("NET_Create"),
        close: sym!("NET_Close"),
        start_client: sym!("NET_StartClient"),
        start_server: sym!("NET_StartServer"),
        last_startup_error: sym!("NET_LastStartupError"),
        receive: sym!("NET_Receive"),
        rcv_guid: sym!("NETRCV_GUID"),
        rcv_raw_data: sym!("NETRCV_RawData"),
        rcv_length_bits: sym!("NETRCV_LengthBits"),
        snd_start: sym!("NETSND_Start"),
        snd_write_bytes: sym!("NETSND_WriteBytes"),
        snd_send: sym!("NETSND_Send"),
        close_connection: sym!("NET_CloseConnection"),
        get_guid: sym!("NET_GetGUID"),
        get_last_ping: sym!("NET_GetLastPing"),
        _lib: lib,
    })
}

/// Panics, rather than skipping, when the DLL is missing: an interop run that tests nothing must fail.
fn api() -> &'static Api {
    static API: OnceLock<Result<Api, String>> = OnceLock::new();
    match API.get_or_init(load) {
        Ok(api) => api,
        Err(e) => panic!("{e}"),
    }
}

/// RakNet's `PacketReliability` values Facepunch uses.
pub const UNRELIABLE: i32 = 0;
pub const RELIABLE: i32 = 2;
pub const RELIABLE_ORDERED: i32 = 3;
const MEDIUM_PRIORITY: i32 = 2;

pub const ID_CONNECTION_REQUEST_ACCEPTED: u8 = 16;
pub const ID_NEW_INCOMING_CONNECTION: u8 = 19;
pub const ID_DISCONNECTION_NOTIFICATION: u8 = 21;
pub const ID_CONNECTION_LOST: u8 = 22;

#[derive(Debug, Clone)]
pub struct Packet {
    pub guid: u64,
    pub data: Vec<u8>,
}

impl Packet {
    pub fn id(&self) -> u8 {
        self.data.first().copied().unwrap_or(0xff)
    }
}

/// One native RakPeer, owned by one test thread.
pub struct Native {
    api: &'static Api,
    nw: Nw,
}

impl Native {
    fn create() -> Self {
        let api = api();
        // SAFETY: NET_Create takes no arguments and returns a fresh peer we own until NET_Close.
        let nw = unsafe { (api.create)() };
        assert!(!nw.is_null(), "NET_Create returned null");
        Self { api, nw }
    }

    fn startup_error(&self) -> String {
        // SAFETY: `nw` is live; the export returns null or a NUL-terminated string it owns.
        let p = unsafe { (self.api.last_startup_error)(self.nw) };
        if p.is_null() {
            return String::new();
        }
        // SAFETY: checked non-null above; the string outlives this copy.
        unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned()
    }

    /// A server on 127.0.0.1:`port`, started the way `Peer.CreateServer` does.
    pub fn server(port: u16) -> Self {
        let n = Self::create();
        let ip = CString::from(c"127.0.0.1");
        // SAFETY: `nw` is live and `ip` is NUL-terminated for the duration of the call.
        let rc = unsafe { (n.api.start_server)(n.nw, ip.as_ptr(), i32::from(port), 32) };
        assert_eq!(rc, 0, "NET_StartServer: {}", n.startup_error());
        n
    }

    /// A client connecting to 127.0.0.1:`port` with `Client.Connect`'s 12 tries, 400 ms apart.
    pub fn client(port: u16) -> Self {
        let n = Self::create();
        let host = CString::from(c"127.0.0.1");
        // SAFETY: as in `server`; timeout 0 means RakNet's default.
        let rc = unsafe { (n.api.start_client)(n.nw, host.as_ptr(), i32::from(port), 12, 400, 0) };
        assert_eq!(rc, 0, "NET_StartClient: {}", n.startup_error());
        n
    }

    pub fn guid(&self) -> u64 {
        // SAFETY: `nw` is live.
        unsafe { (self.api.get_guid)(self.nw) }
    }

    /// Everything RakNet has queued for the application, internal notifications included.
    pub fn poll(&mut self) -> Vec<Packet> {
        let mut out = Vec::new();
        // SAFETY: `nw` is live; the packet accessors read the packet NET_Receive just took, whose
        // buffer stays valid until the next NET_Receive, and we copy it out before then.
        unsafe {
            while (self.api.receive)(self.nw) != 0 {
                let bits = (self.api.rcv_length_bits)(self.nw);
                let len = usize::try_from(bits).unwrap_or(0) / 8;
                let ptr = (self.api.rcv_raw_data)(self.nw);
                let data = if ptr.is_null() {
                    Vec::new()
                } else {
                    std::slice::from_raw_parts(ptr, len).to_vec()
                };
                out.push(Packet {
                    guid: (self.api.rcv_guid)(self.nw),
                    data,
                });
            }
        }
        out
    }

    /// `NETSND_Start` + `WriteBytes` + `Send`, at MEDIUM priority like `Priority.Normal`.
    pub fn send(&mut self, guid: u64, data: &[u8], reliability: i32, channel: i32) {
        let len = i32::try_from(data.len()).unwrap_or(i32::MAX);
        // SAFETY: `nw` is live and `data` is valid for `len` bytes during the call.
        let sent = unsafe {
            (self.api.snd_start)(self.nw);
            (self.api.snd_write_bytes)(self.nw, data.as_ptr(), len);
            (self.api.snd_send)(self.nw, guid, MEDIUM_PRIORITY, reliability, channel)
        };
        assert_ne!(sent, 0, "NETSND_Send refused a message");
    }

    pub fn close_connection(&mut self, guid: u64) {
        // SAFETY: `nw` is live.
        unsafe { (self.api.close_connection)(self.nw, guid) }
    }

    pub fn last_ping(&self, guid: u64) -> i32 {
        // SAFETY: `nw` is live.
        unsafe { (self.api.get_last_ping)(self.nw, guid) }
    }
}

impl Drop for Native {
    fn drop(&mut self) {
        // SAFETY: `nw` came from NET_Create and is closed exactly once.
        unsafe { (self.api.close)(self.nw) }
    }
}
