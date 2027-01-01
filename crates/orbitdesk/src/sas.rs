//! Ctrl+Alt+Del on a Windows computer with the service. Only a program in
//! session 0 makes it happen, and the host runs in the session at the console,
//! where `SendSAS` does nothing and says nothing. So the host asks the service
//! that started it, over a pipe that only SYSTEM may open and that serves that
//! host alone.

use anyhow::{anyhow, bail, Result};
use std::io::{BufRead, BufReader, Read, Write};

/// The variable in which the service tells its host the pipe's name.
pub const VAR: &str = "ORBITDESK_SAS_PIPE";

/// The service's side of one ask: press, and say how it went.
fn answer(pipe: &mut (impl Read + Write), press: impl FnOnce() -> Result<()>) {
    let mut ask = [0u8];
    if pipe.read_exact(&mut ask).is_err() {
        return;
    }
    let said = match press() {
        Ok(()) => "done".to_string(),
        Err(e) => format!("{e:#}").replace('\n', " "),
    };
    let _ = writeln!(pipe, "{said}").and_then(|_| pipe.flush());
    // Until they hang up, or what was said could be lost with the link.
    let _ = pipe.read(&mut ask);
}

/// The host's side: well only when it was pressed, else why not.
fn ask(mut pipe: impl Read + Write) -> Result<()> {
    pipe.write_all(&[1]).and_then(|_| pipe.flush()).map_err(|e| anyhow!("the Orbitdesk service can't be asked: {e}"))?;
    let mut said = String::new();
    BufReader::new(pipe).read_line(&mut said).map_err(|e| anyhow!("the Orbitdesk service didn't answer: {e}"))?;
    match said.trim_end() {
        "done" => Ok(()),
        "" => bail!("the Orbitdesk service didn't answer"),
        why => bail!("{why}"),
    }
}

#[cfg(windows)]
pub mod win {
    use super::*;
    use std::{
        fs::{File, OpenOptions},
        os::windows::io::{AsRawHandle, FromRawHandle},
        sync::{
            atomic::{AtomicBool, Ordering},
            Arc,
        },
        time::Duration,
    };
    use windows::{
        core::{w, HSTRING, PCWSTR},
        Win32::{
            Foundation::{LocalFree, ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, HANDLE, HLOCAL},
            Security::{
                Authorization::{ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1},
                PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES,
            },
            Storage::FileSystem::{FlushFileBuffers, FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX},
            System::{
                LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32},
                Pipes::{
                    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, GetNamedPipeClientProcessId, PIPE_READMODE_BYTE,
                    PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT,
                },
                Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD},
            },
        },
    };

    /// Who may open the pipe: SYSTEM and no one else.
    pub const SYSTEM_ONLY: &str = "D:P(A;;GA;;;SY)";

    /// A pipe nobody is served on yet.
    pub struct Pipe {
        /// What the host is told.
        pub name: String,
        pipe: File,
    }

    impl Pipe {
        /// `who` says, as a security descriptor, who may open it.
        pub fn new(who: &str) -> Result<Pipe> {
            let name = format!(r"\\.\pipe\orbitdesk-sas-{:032x}", rand::random::<u128>());
            let mut descriptor = PSECURITY_DESCRIPTOR::default();
            unsafe {
                ConvertStringSecurityDescriptorToSecurityDescriptorW(&HSTRING::from(who), SDDL_REVISION_1, &mut descriptor, None)?;
                let access = SECURITY_ATTRIBUTES {
                    nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
                    lpSecurityDescriptor: descriptor.0,
                    bInheritHandle: false.into(),
                };
                let handle = CreateNamedPipeW(
                    &HSTRING::from(name.as_str()),
                    PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE,
                    PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                    1,
                    512,
                    512,
                    0,
                    Some(&access),
                );
                let failed = handle.is_invalid().then(windows::core::Error::from_win32);
                LocalFree(Some(HLOCAL(descriptor.0)));
                if let Some(e) = failed {
                    bail!("can't make the Ctrl+Alt+Del pipe: {e}");
                }
                Ok(Pipe { name, pipe: File::from_raw_handle(handle.0) })
            }
        }

        /// Answers the process `host`, and it alone, on a thread of its own
        /// until the returned value is dropped.
        pub fn serve(self, host: u32, press: fn() -> Result<()>) -> Served {
            let stop = Arc::new(AtomicBool::new(false));
            let (stopped, name) = (stop.clone(), self.name);
            let mut pipe = self.pipe;
            let thread = std::thread::spawn(move || {
                let handle = HANDLE(pipe.as_raw_handle());
                while !stopped.load(Ordering::Acquire) {
                    // One that connected before this was called is there too.
                    if let Err(e) = unsafe { ConnectNamedPipe(handle, None) } {
                        if e.code() != ERROR_PIPE_CONNECTED.to_hresult() {
                            tracing::warn!("Ctrl+Alt+Del pipe: {e}");
                            std::thread::sleep(Duration::from_secs(1));
                        }
                    }
                    let mut caller = 0u32;
                    let known = unsafe { GetNamedPipeClientProcessId(handle, &mut caller) }.is_ok();
                    if known && caller == host && !stopped.load(Ordering::Acquire) {
                        answer(&mut pipe, press);
                    }
                    unsafe {
                        let _ = FlushFileBuffers(handle);
                        let _ = DisconnectNamedPipe(handle);
                    }
                }
            });
            Served { stop, name, thread }
        }
    }

    /// A pipe being served.
    pub struct Served {
        stop: Arc<AtomicBool>,
        name: String,
        thread: std::thread::JoinHandle<()>,
    }

    impl Drop for Served {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::Release);
            // Wakes the thread where it waits for a caller. It may not be
            // there yet, so this is tried until it has ended.
            for _ in 0..100 {
                if self.thread.is_finished() {
                    break;
                }
                let _ = open(&self.name);
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    }

    fn open(name: &str) -> std::io::Result<File> {
        OpenOptions::new().read(true).write(true).open(name)
    }

    /// As `open`, waiting out the moment between one caller and the next.
    fn open_when_free(name: &str) -> std::io::Result<File> {
        let mut tries = 0;
        loop {
            match open(name) {
                Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY.0 as i32) && tries < 100 => {
                    tries += 1;
                    std::thread::sleep(Duration::from_millis(20));
                }
                opened => return opened,
            }
        }
    }

    /// Asks the service on the pipe `name` for Ctrl+Alt+Del.
    pub fn ask_service(name: &str) -> Result<()> {
        let (said, heard) = std::sync::mpsc::channel();
        let name = name.to_string();
        std::thread::spawn(move || {
            let result = open_when_free(&name).map_err(|e| anyhow!("can't reach the Orbitdesk service: {e}")).and_then(ask);
            let _ = said.send(result);
        });
        heard.recv_timeout(Duration::from_secs(10)).unwrap_or_else(|_| Err(anyhow!("the Orbitdesk service didn't answer")))
    }

    /// Where Windows says who may press Ctrl+Alt+Del, and the value's name.
    pub const SETTING: (&str, &str) = (r"SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System", "SoftwareSASGeneration");

    /// A number in this computer's registry (HKEY_LOCAL_MACHINE).
    pub fn machine_dword(key: &str, name: &str) -> Option<u32> {
        let (mut value, mut size) = (0u32, 4u32);
        let read = unsafe {
            RegGetValueW(
                HKEY_LOCAL_MACHINE,
                &HSTRING::from(key),
                &HSTRING::from(name),
                RRF_RT_REG_DWORD,
                None,
                Some((&mut value as *mut u32).cast()),
                Some(&mut size),
            )
        };
        read.is_ok().then_some(value)
    }

    /// Whether Windows lets a service press Ctrl+Alt+Del (the setting the
    /// service's install makes; 1 and 3 allow services).
    fn allowed() -> bool {
        machine_dword(SETTING.0, SETTING.1).is_some_and(|value| value & 1 != 0)
    }

    /// `SendSAS`, which works from the service alone, and only with the
    /// setting: without it, it does nothing and says nothing.
    pub fn press() -> Result<()> {
        if !allowed() {
            bail!("Windows on that computer doesn't let a service press Ctrl+Alt+Del (the SoftwareSASGeneration setting)");
        }
        unsafe {
            // From the system folder alone: this process is SYSTEM, and the
            // program's folder is otherwise looked in first.
            let lib = LoadLibraryExW(PCWSTR(w!("sas.dll").0), None, LOAD_LIBRARY_SEARCH_SYSTEM32).map_err(|e| anyhow!("sas.dll: {e}"))?;
            let f = GetProcAddress(lib, windows::core::s!("SendSAS")).ok_or_else(|| anyhow!("SendSAS is missing"))?;
            let send: extern "system" fn(i32) = std::mem::transmute(f);
            send(0);
        }
        tracing::info!("pressed Ctrl+Alt+Del");
        Ok(())
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        /// Anyone may open it, which a test can't do without.
        const ANYONE: &str = "D:P(A;;GA;;;WD)";

        #[test]
        fn the_host_alone_is_served() {
            let pipe = Pipe::new(ANYONE).unwrap();
            let name = pipe.name.clone();
            let served = pipe.serve(std::process::id(), || Ok(()));
            ask_service(&name).unwrap();
            // And again: the next ask of the same host.
            ask_service(&name).unwrap();
            drop(served);
            let pipe = Pipe::new(ANYONE).unwrap();
            let name = pipe.name.clone();
            let _served = pipe.serve(std::process::id() + 1, || panic!("pressed for another program"));
            assert!(ask_service(&name).is_err());
        }

        #[test]
        fn why_it_wasnt_pressed_reaches_the_host() {
            let pipe = Pipe::new(ANYONE).unwrap();
            let name = pipe.name.clone();
            let _served = pipe.serve(std::process::id(), || bail!("not today"));
            assert_eq!(ask_service(&name).unwrap_err().to_string(), "not today");
        }

        #[test]
        fn only_system_may_open_the_pipe() {
            let pipe = Pipe::new(SYSTEM_ONLY).unwrap();
            // Tests don't run as SYSTEM.
            let refused = open(&pipe.name).unwrap_err();
            assert_eq!(refused.kind(), std::io::ErrorKind::PermissionDenied, "{refused}");
        }
    }
}
