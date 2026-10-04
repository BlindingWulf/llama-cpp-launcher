//! OS boundaries; the app and its tests never synthesize desktop input.
use anyhow::{Context, Result, ensure};
#[cfg(windows)]
use std::os::windows::{ffi::OsStrExt, io::AsRawHandle, process::CommandExt};
use std::{
    io::Read,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};
#[cfg(windows)]
use windows::{
    Win32::{
        Foundation::{CloseHandle, FILETIME, HANDLE},
        NetworkManagement::IpHelper::*,
        Storage::FileSystem::*,
        System::{JobObjects::*, Threading::*},
    },
    core::{PCWSTR, PWSTR},
};
pub fn hidden(command: &mut Command) -> &mut Command {
    #[cfg(windows)]
    command.creation_flags(0x08000000);
    command
}
pub fn run(exe: &Path, args: &[&str], timeout: Duration) -> Result<String> {
    let mut command = Command::new(exe);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(parent) = exe.parent().filter(|p| !p.as_os_str().is_empty()) {
        command.current_dir(parent);
    }
    let mut child = hidden(&mut command).spawn().with_context(|| {
        format!(
            "Cannot run {}",
            exe.file_name().unwrap_or_default().to_string_lossy()
        )
    })?;
    let mut job = match Job::attach(&child) {
        Ok(job) => job,
        Err(e) => {
            let _ = child.kill();
            return Err(e);
        }
    };
    let out = child.stdout.take().context("Missing stdout")?;
    let err = child.stderr.take().context("Missing stderr")?;
    let read = |mut pipe: Box<dyn Read + Send>| {
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            let _ = pipe.by_ref().take(2_000_000).read_to_end(&mut bytes);
            let _ = std::io::copy(&mut pipe, &mut std::io::sink());
            String::from_utf8_lossy(&bytes).into_owned()
        })
    };
    let stdout = read(Box::new(out));
    let stderr = read(Box::new(err));
    let start = Instant::now();
    let status = loop {
        if let Some(s) = child.try_wait()? {
            break s;
        }
        if start.elapsed() > timeout {
            let _ = child.kill();
            let _ = child.wait();
            anyhow::bail!("Background process timed out");
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let text = format!(
        "{}\n{}",
        stdout.join().unwrap_or_default(),
        stderr.join().unwrap_or_default()
    );
    job.detach()?;
    ensure!(
        status.success(),
        "Background process failed ({status}): {}",
        text.chars().take(1000).collect::<String>()
    );
    Ok(text)
}
pub fn replace_file(source: &Path, target: &Path) -> Result<()> {
    #[cfg(windows)]
    {
        let a: Vec<u16> = source.as_os_str().encode_wide().chain(Some(0)).collect();
        let b: Vec<u16> = target.as_os_str().encode_wide().chain(Some(0)).collect();
        unsafe {
            MoveFileExW(
                PCWSTR(a.as_ptr()),
                PCWSTR(b.as_ptr()),
                MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
            )?;
        }
    }
    #[cfg(not(windows))]
    std::fs::rename(source, target)?;
    Ok(())
}
pub struct Job {
    #[cfg(windows)]
    handle: HANDLE,
}
// Owned handle, moved only together with its process supervisor.
#[cfg(windows)]
unsafe impl Send for Job {}
impl Job {
    pub fn attach(child: &Child) -> Result<Self> {
        #[cfg(windows)]
        unsafe {
            let handle = CreateJobObjectW(None, PCWSTR::null())?;
            let mut job = Self { handle };
            job.limits(true)?;
            AssignProcessToJobObject(handle, HANDLE(child.as_raw_handle()))?;
            Ok(job)
        }
        #[cfg(not(windows))]
        {
            let _ = child;
            Ok(Self {})
        }
    }
    #[cfg(windows)]
    fn limits(&mut self, kill: bool) -> Result<()> {
        let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        if kill {
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        }
        unsafe {
            SetInformationJobObject(
                self.handle,
                JobObjectExtendedLimitInformation,
                &info as *const _ as _,
                std::mem::size_of_val(&info) as u32,
            )?;
        }
        Ok(())
    }
    pub fn detach(&mut self) -> Result<()> {
        #[cfg(windows)]
        self.limits(false)?;
        Ok(())
    }
}
impl Drop for Job {
    fn drop(&mut self) {
        #[cfg(windows)]
        unsafe {
            let _ = CloseHandle(self.handle);
        }
    }
}
#[derive(Clone, Debug)]
pub struct Identity {
    pub pid: u32,
    pub started: i64,
    pub exe: PathBuf,
}
#[cfg(windows)]
unsafe fn identity_handle(handle: HANDLE, pid: u32) -> Result<Identity> {
    let mut created = FILETIME::default();
    let mut exit = created;
    let mut kernel = created;
    let mut user = created;
    unsafe {
        GetProcessTimes(handle, &mut created, &mut exit, &mut kernel, &mut user)?;
    }
    let mut buffer = vec![0u16; 32768];
    let mut size = buffer.len() as u32;
    unsafe {
        QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buffer.as_mut_ptr()),
            &mut size,
        )?;
    }
    Ok(Identity {
        pid,
        started: ((created.dwHighDateTime as u64) << 32 | created.dwLowDateTime as u64) as i64,
        exe: PathBuf::from(String::from_utf16(&buffer[..size as usize])?),
    })
}
pub fn identity(pid: u32) -> Result<Identity> {
    #[cfg(windows)]
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid)?;
        let result = (|| -> Result<Identity> {
            let mut created = FILETIME::default();
            let mut exit = created;
            let mut kernel = created;
            let mut user = created;
            GetProcessTimes(handle, &mut created, &mut exit, &mut kernel, &mut user)?;
            let mut buffer = vec![0u16; 32768];
            let mut size = buffer.len() as u32;
            QueryFullProcessImageNameW(
                handle,
                PROCESS_NAME_WIN32,
                PWSTR(buffer.as_mut_ptr()),
                &mut size,
            )?;
            Ok(Identity {
                pid,
                started: ((created.dwHighDateTime as u64) << 32 | created.dwLowDateTime as u64)
                    as i64,
                exe: PathBuf::from(String::from_utf16(&buffer[..size as usize])?),
            })
        })();
        let _ = CloseHandle(handle);
        result
    }
    #[cfg(not(windows))]
    {
        let _ = pid;
        anyhow::bail!("Process identity requires Windows")
    }
}
pub fn terminate(expected: &Identity) -> Result<()> {
    let current = identity(expected.pid)?;
    ensure!(
        same_identity(expected, &current),
        "Process ownership changed; no process was stopped"
    );
    #[cfg(windows)]
    unsafe {
        let handle = OpenProcess(
            PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION,
            false,
            expected.pid,
        )?;
        let result = (|| -> Result<()> {
            let current = identity_handle(handle, expected.pid)?;
            ensure!(
                same_identity(expected, &current),
                "Process ownership changed; no process was stopped"
            );
            TerminateProcess(handle, 0)?;
            Ok(())
        })();
        let _ = CloseHandle(handle);
        result?;
    }
    Ok(())
}
pub fn same_identity(a: &Identity, b: &Identity) -> bool {
    a.pid == b.pid
        && a.started == b.started
        && a.exe
            .to_string_lossy()
            .eq_ignore_ascii_case(&b.exe.to_string_lossy())
}
pub fn working_set(id: &Identity, gib: i64) -> Result<()> {
    ensure!((1..=1024).contains(&gib), "Invalid working-set ceiling");
    let current = identity(id.pid)?;
    ensure!(same_identity(id, &current), "Process identity changed");
    #[cfg(windows)]
    unsafe {
        let handle = OpenProcess(
            PROCESS_SET_QUOTA | PROCESS_QUERY_LIMITED_INFORMATION,
            false,
            id.pid,
        )?;
        let result = (|| -> Result<()> {
            let current = identity_handle(handle, id.pid)?;
            ensure!(same_identity(id, &current), "Process identity changed");
            windows::Win32::System::Memory::SetProcessWorkingSetSizeEx(
                handle,
                16 * 1024 * 1024,
                gib as usize * 1024 * 1024 * 1024,
                windows::Win32::System::Memory::QUOTA_LIMITS_HARDWS_MIN_DISABLE
                    | windows::Win32::System::Memory::QUOTA_LIMITS_HARDWS_MAX_ENABLE,
            )?;
            Ok(())
        })();
        let _ = CloseHandle(handle);
        result?;
    }
    Ok(())
}
pub fn port_owners(port: u16) -> Result<Vec<u32>> {
    #[cfg(windows)]
    unsafe {
        let mut owners = Vec::new();
        for af in [2u32, 23u32] {
            let mut size = 0u32;
            let _ =
                GetExtendedTcpTable(None, &mut size, false, af, TCP_TABLE_OWNER_PID_LISTENER, 0);
            ensure!(size <= 16_000_000, "Unexpected TCP table size");
            let mut buffer = vec![0u32; (size as usize).div_ceil(4) + 1];
            let code = GetExtendedTcpTable(
                Some(buffer.as_mut_ptr() as _),
                &mut size,
                false,
                af,
                TCP_TABLE_OWNER_PID_LISTENER,
                0,
            );
            ensure!(code == 0, "Cannot inspect TCP owners ({code})");
            let count = buffer[0] as usize;
            let stride = if af == 2 { 6 } else { 14 };
            ensure!(count * stride < buffer.len(), "Invalid TCP table");
            for row in buffer[1..].chunks(stride).take(count) {
                let raw = row[if af == 2 { 2 } else { 5 }];
                if u16::from_be(raw as u16) == port {
                    owners.push(row[if af == 2 { 5 } else { 13 }]);
                }
            }
        }
        owners.sort_unstable();
        owners.dedup();
        Ok(owners)
    }
    #[cfg(not(windows))]
    {
        let _ = port;
        Ok(Vec::new())
    }
}
pub struct Instance {
    #[cfg(windows)]
    handle: HANDLE,
}
impl Instance {
    pub fn acquire(root: &Path) -> Result<Self> {
        #[cfg(windows)]
        unsafe {
            use sha2::{Digest, Sha256};
            let id = format!(
                "Local\\LlamaLauncherRust-{:x}",
                Sha256::digest(root.to_string_lossy().to_lowercase().as_bytes())
            );
            let name: Vec<u16> = id.encode_utf16().chain(Some(0)).collect();
            let handle = CreateMutexW(None, true, PCWSTR(name.as_ptr()))?;
            if windows::Win32::Foundation::GetLastError()
                == windows::Win32::Foundation::ERROR_ALREADY_EXISTS
            {
                let _ = CloseHandle(handle);
                anyhow::bail!("The Rust launcher is already open for this settings directory");
            }
            Ok(Self { handle })
        }
        #[cfg(not(windows))]
        {
            let _ = root;
            Ok(Self {})
        }
    }
}
impl Drop for Instance {
    fn drop(&mut self) {
        #[cfg(windows)]
        unsafe {
            let _ = ReleaseMutex(self.handle);
            let _ = CloseHandle(self.handle);
        }
    }
}
