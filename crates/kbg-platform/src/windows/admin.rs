//! Running with administrator rights, which typing into administrators' windows needs.
//!
//! The app's own folder can be changed by any program of the user, so nothing in it may get these
//! rights without Windows asking. A copy of the exe alone goes to Program Files, which only
//! administrators can change (one UAC prompt, again after an update), with a scheduled task that
//! starts it. The app then starts the task instead of itself. The copy reads the settings and
//! packs of its home (`home.txt` next to it) but writes only to its own folder, and starts the
//! panel with the user's normal rights.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

use windows::Win32::Foundation::{CloseHandle, HANDLE, HLOCAL, LocalFree, WAIT_OBJECT_0};
use windows::Win32::Security::Authorization::ConvertSidToStringSidW;
use windows::Win32::Security::{
    DuplicateTokenEx, GetTokenInformation, SecurityImpersonation, TOKEN_ACCESS_MASK,
    TOKEN_ADJUST_DEFAULT, TOKEN_ADJUST_SESSIONID, TOKEN_ASSIGN_PRIMARY, TOKEN_DUPLICATE,
    TOKEN_ELEVATION, TOKEN_ELEVATION_TYPE, TOKEN_QUERY, TOKEN_USER, TokenElevation,
    TokenElevationType, TokenElevationTypeDefault, TokenPrimary, TokenUser,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
};
use windows::Win32::System::TaskScheduler::{
    ITaskFolder, ITaskService, TASK_CREATE_OR_UPDATE, TASK_LOGON_INTERACTIVE_TOKEN, TaskScheduler,
};
use windows::Win32::System::Threading::{
    CREATE_UNICODE_ENVIRONMENT, CreateProcessWithTokenW, GetCurrentProcess, GetExitCodeProcess,
    INFINITE, OpenProcess, OpenProcessToken, PROCESS_INFORMATION,
    PROCESS_QUERY_LIMITED_INFORMATION, STARTUPINFOW, WaitForSingleObject,
};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Shell::{
    FOLDERID_ProgramFiles, KF_FLAG_DEFAULT, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS,
    SHELLEXECUTEINFOW, SHGetKnownFolderPath, ShellExecuteExW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetShellWindow, GetWindowThreadProcessId, SW_SHOWNORMAL,
};
use windows::core::{BSTR, HSTRING, PCWSTR, PWSTR, w};

use kbg_settings::HOME_FILE;

use crate::{AdminCopy, AdminStep};

/// The folder in Program Files, with one below it for each user, and the task's name.
const NAME: &str = if cfg!(debug_assertions) {
    "Keyboard Gobloon Administrator (debug)"
} else {
    "Keyboard Gobloon Administrator"
};
const EXE: &str = "KeyboardGobloon.exe";
/// How long the running app gets to exit.
const EXIT_WAIT: Duration = Duration::from_secs(15);

type Result<T> = std::result::Result<T, String>;

fn text(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// A handle closed on drop.
struct Handle(HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: owned by this value.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

fn token_of(process: HANDLE, access: TOKEN_ACCESS_MASK) -> Result<Handle> {
    let mut token = HANDLE::default();
    // SAFETY: the handle is written into the local and owned from here on.
    unsafe { OpenProcessToken(process, access, &mut token) }.map_err(text)?;
    Ok(Handle(token))
}

fn own_token() -> Result<Handle> {
    // SAFETY: a pseudo handle that needs no closing.
    token_of(unsafe { GetCurrentProcess() }, TOKEN_QUERY)
}

fn elevated(token: &Handle) -> bool {
    let mut value = TOKEN_ELEVATION::default();
    let mut size = 0;
    // SAFETY: the buffer and its size match.
    let done = unsafe {
        GetTokenInformation(
            token.0,
            TokenElevation,
            Some((&raw mut value).cast()),
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut size,
        )
    };
    done.is_ok() && value.TokenIsElevated != 0
}

fn is_elevated() -> bool {
    own_token().is_ok_and(|t| elevated(&t))
}

/// Whether what this process types reaches the window in front: Windows keeps it from programs with
/// administrator rights when we have none, without telling us.
pub fn types_into_front() -> bool {
    if is_elevated() {
        return true;
    }
    let mut pid = 0;
    // SAFETY: plain queries; the handle is owned from here on.
    let process = unsafe {
        GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut pid));
        OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid)
    };
    let Ok(process) = process.map(Handle) else {
        return false;
    };
    // An administrator's process does not show its token.
    token_of(process.0, TOKEN_QUERY).is_ok_and(|token| !elevated(&token))
}

/// The user of `token`, as `S-1-5-21-...`.
fn user_of(token: &Handle) -> Result<String> {
    // Aligned for the pointer the structure begins with.
    let mut buffer = [0u64; 32];
    let mut size = 0;
    // SAFETY: the buffer and its size match; the SID lies in the buffer, the string is copied
    // before it is freed.
    unsafe {
        GetTokenInformation(
            token.0,
            TokenUser,
            Some(buffer.as_mut_ptr().cast()),
            size_of_val(&buffer) as u32,
            &mut size,
        )
        .map_err(text)?;
        let user = &*buffer.as_ptr().cast::<TOKEN_USER>();
        let mut name = PWSTR::null();
        ConvertSidToStringSidW(user.User.Sid, &mut name).map_err(text)?;
        let sid = name.to_string().map_err(text);
        let _ = LocalFree(Some(HLOCAL(name.0.cast())));
        sid
    }
}

/// Whether this user can get administrator rights by saying yes. Not someone who must enter
/// another account's password: the app would run as that account. Nor with UAC switched off,
/// where everything has the rights already.
pub fn admin_possible() -> bool {
    let Ok(token) = own_token() else { return false };
    let mut kind = TOKEN_ELEVATION_TYPE::default();
    let mut size = 0;
    // SAFETY: the buffer and its size match.
    let done = unsafe {
        GetTokenInformation(
            token.0,
            TokenElevationType,
            Some((&raw mut kind).cast()),
            size_of::<TOKEN_ELEVATION_TYPE>() as u32,
            &mut size,
        )
    };
    done.is_ok() && kind != TokenElevationTypeDefault
}

/// The copy's folder. From Windows itself: a program could change the environment variables.
fn folder() -> Result<PathBuf> {
    // SAFETY: the string is copied, then freed.
    let programs = unsafe {
        let path =
            SHGetKnownFolderPath(&FOLDERID_ProgramFiles, KF_FLAG_DEFAULT, None).map_err(text)?;
        let programs = path.to_string().map_err(text);
        windows::Win32::System::Com::CoTaskMemFree(Some(path.0 as _));
        programs?
    };
    Ok(Path::new(&programs)
        .join(NAME)
        .join(user_of(&own_token()?)?))
}

/// Where the copy lies, or would.
pub fn admin_folder() -> Option<PathBuf> {
    folder().ok()
}

fn same_bytes(a: &Path, b: &Path) -> std::io::Result<bool> {
    let (mut a, mut b) = (std::fs::File::open(a)?, std::fs::File::open(b)?);
    let mut left = a.metadata()?.len();
    if left != b.metadata()?.len() {
        return Ok(false);
    }
    let (mut x, mut y) = (vec![0; 1 << 16], vec![0; 1 << 16]);
    while left > 0 {
        let n = left.min(1 << 16) as usize;
        a.read_exact(&mut x[..n])?;
        b.read_exact(&mut y[..n])?;
        if x[..n] != y[..n] {
            return Ok(false);
        }
        left -= n as u64;
    }
    Ok(true)
}

fn copy_in(folder: &Path, home: &Path) -> AdminCopy {
    let same = |a: &Path, b: &Path| {
        a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
    };
    if !kbg_settings::home_of(folder).is_some_and(|h| same(&h, home)) {
        AdminCopy::None
    } else if same_bytes(&folder.join(EXE), &home.join(EXE)).unwrap_or(false) {
        AdminCopy::Current
    } else {
        AdminCopy::Old
    }
}

/// The protected copy of the app in `home`.
pub fn admin_copy(home: &Path) -> AdminCopy {
    folder().map_or(AdminCopy::None, |f| copy_in(&f, home))
}

/// Runs `exe` with administrator rights for `step`: Windows asks the user. Waits for it with
/// `wait`; false when refused or failed.
pub fn request_admin(exe: &Path, step: AdminStep, wait: bool) -> bool {
    let (file, args) = (HSTRING::from(exe), HSTRING::from(step.flag()));
    // On a thread of its own: the shell may handle messages meanwhile, and the panel's window
    // must not get any in the middle of a frame.
    let run = move || {
        let mut info = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
            lpVerb: w!("runas"),
            lpFile: PCWSTR(file.as_ptr()),
            lpParameters: PCWSTR(args.as_ptr()),
            nShow: SW_SHOWNORMAL.0,
            ..Default::default()
        };
        // SAFETY: the strings outlive the call; the process handle is closed after the wait.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            if let Err(e) = ShellExecuteExW(&mut info) {
                log::info!("no administrator rights: {e}");
                return false;
            }
            if info.hProcess.is_invalid() {
                return false;
            }
            let process = Handle(info.hProcess);
            let mut code = 0;
            !wait
                || WaitForSingleObject(process.0, INFINITE) == WAIT_OBJECT_0
                    && GetExitCodeProcess(process.0, &mut code).is_ok()
                    && code == 0
        }
    };
    std::thread::spawn(run).join().unwrap_or(false)
}

/// The scheduler's root folder.
fn tasks() -> Result<ITaskFolder> {
    // SAFETY: plain COM calls on this thread.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let service: ITaskService =
            CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER).map_err(text)?;
        let none = VARIANT::default();
        service.Connect(&none, &none, &none, &none).map_err(text)?;
        service.GetFolder(&BSTR::from("\\")).map_err(text)
    }
}

fn task_name(user: &str) -> BSTR {
    BSTR::from(format!("{NAME} {user}"))
}

/// The task: `exe` for `user` with the highest rights, only when asked for, for as long as it runs.
fn task_xml(exe: &Path, user: &str, rights: &str) -> String {
    let exe = exe
        .display()
        .to_string()
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    // Priority 5: a task's default, 7, is below the programs the user types in.
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo>
    <Description>Starts Keyboard Gobloon with administrator rights. Switched on and off on its General tab.</Description>
  </RegistrationInfo>
  <Principals>
    <Principal id="Author">
      <UserId>{user}</UserId>
      <LogonType>InteractiveToken</LogonType>
      <RunLevel>{rights}</RunLevel>
    </Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>Parallel</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>5</Priority>
  </Settings>
  <Actions Context="Author">
    <Exec><Command>"{exe}"</Command></Exec>
  </Actions>
</Task>"#
    )
}

/// The user may start the task; only administrators may change it.
fn task_access(user: &str) -> String {
    format!("D:P(A;;FA;;;BA)(A;;FA;;;SY)(A;;FRFX;;;{user})")
}

fn register_task(name: &BSTR, xml: &str, access: &str) -> Result<()> {
    let none = VARIANT::default();
    // SAFETY: a COM call with strings that outlive it.
    unsafe {
        tasks()?.RegisterTask(
            name,
            &BSTR::from(xml),
            TASK_CREATE_OR_UPDATE.0,
            &none,
            &none,
            TASK_LOGON_INTERACTIVE_TOKEN,
            &VARIANT::from(BSTR::from(access)),
        )
    }
    .map(drop)
    .map_err(text)
}

fn run_task(name: &BSTR) -> Result<()> {
    // SAFETY: COM calls with strings that outlive them.
    unsafe {
        let task = tasks()?.GetTask(name).map_err(text)?;
        task.Run(&VARIANT::default()).map(drop).map_err(text)
    }
}

/// Starts the protected copy through its task, without a question.
pub fn start_admin_copy() -> bool {
    let started = own_token()
        .and_then(|t| user_of(&t))
        .and_then(|user| run_task(&task_name(&user)));
    if let Err(e) = &started {
        log::error!("the administrator copy could not be started: {e}");
    }
    started.is_ok()
}

/// One argument of a command line. None of ours has quotes.
fn quoted(arg: &str) -> String {
    // A backslash before the closing quote would keep it from closing.
    let slashes = arg.len() - arg.trim_end_matches('\\').len();
    format!("\"{arg}{}\"", "\\".repeat(slashes))
}

/// The token of the user's desktop (Explorer): normal rights, the same user as this process.
fn desktop_token() -> Result<Handle> {
    let mut pid = 0;
    // SAFETY: plain queries; the handles are closed on drop.
    unsafe {
        GetWindowThreadProcessId(GetShellWindow(), Some(&mut pid));
        if pid == 0 {
            return Err("no desktop".into());
        }
        let process =
            Handle(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).map_err(text)?);
        let token = token_of(process.0, TOKEN_DUPLICATE | TOKEN_QUERY)?;
        if elevated(&token) {
            return Err("the desktop has administrator rights".into());
        }
        if user_of(&token)? != user_of(&own_token()?)? {
            return Err("the desktop is another user's".into());
        }
        let mut copy = HANDLE::default();
        let access = TOKEN_QUERY
            | TOKEN_DUPLICATE
            | TOKEN_ASSIGN_PRIMARY
            | TOKEN_ADJUST_DEFAULT
            | TOKEN_ADJUST_SESSIONID;
        DuplicateTokenEx(
            token.0,
            access,
            None,
            SecurityImpersonation,
            TokenPrimary,
            &mut copy,
        )
        .map_err(text)?;
        Ok(Handle(copy))
    }
}

/// Starts `exe` with the user's normal rights from a process with administrator rights. Never
/// with more: when that fails it does not start.
pub fn start_as_user(exe: &Path, args: &[String]) -> Result<()> {
    let token = desktop_token()?;
    let line: Vec<String> = std::iter::once(exe.display().to_string())
        .chain(args.iter().cloned())
        .map(|a| quoted(&a))
        .collect();
    let mut line: Vec<u16> = line.join(" ").encode_utf16().chain([0]).collect();
    let start = STARTUPINFOW {
        cb: size_of::<STARTUPINFOW>() as u32,
        ..Default::default()
    };
    let mut process = PROCESS_INFORMATION::default();
    let folder = exe.parent().map(HSTRING::from).unwrap_or_default();
    // SAFETY: the strings outlive the call, the command line can be written to; the handles are
    // closed.
    unsafe {
        CreateProcessWithTokenW(
            token.0,
            Default::default(),
            &HSTRING::from(exe),
            Some(PWSTR(line.as_mut_ptr())),
            CREATE_UNICODE_ENVIRONMENT,
            None,
            &folder,
            &start,
            &mut process,
        )
        .map_err(text)?;
        drop((Handle(process.hProcess), Handle(process.hThread)));
    }
    Ok(())
}

/// Asks the running app to exit and waits for it: the copy's exe is in use while it runs.
fn quit_running() {
    if let Some(pid) = super::update::quit_app() {
        super::update::wait_for_process(pid, EXIT_WAIT);
    }
}

fn make_copy(folder: &Path, home: &Path, user: &str) -> Result<()> {
    let home = home.to_str().ok_or("the folder's name is not readable")?;
    std::fs::create_dir_all(folder).map_err(text)?;
    std::fs::copy(Path::new(home).join(EXE), folder.join(EXE)).map_err(text)?;
    std::fs::write(folder.join(HOME_FILE), home).map_err(text)?;
    register_task(
        &task_name(user),
        &task_xml(&folder.join(EXE), user, "HighestAvailable"),
        &task_access(user),
    )
}

fn remove_copy(folder: &Path, user: &str) -> Result<()> {
    // SAFETY: a COM call with a string that outlives it. A task that is gone already is fine.
    let _ = tasks().map(|t| unsafe { t.DeleteTask(&task_name(user), 0) });
    if folder.is_dir() {
        std::fs::remove_dir_all(folder).map_err(text)?;
    }
    // Stays while another user has a copy.
    if let Some(all) = folder.parent() {
        let _ = std::fs::remove_dir(all);
    }
    Ok(())
}

/// Does `step` for the app in `home`, the folder of this exe; asks for administrator rights first
/// when this process has none. False when it was refused or failed.
pub fn run_admin_step(step: AdminStep, home: &Path) -> bool {
    if step == AdminStep::Remove && admin_copy(home) == AdminCopy::None {
        return true;
    }
    if !is_elevated() {
        return request_admin(&home.join(EXE), step, true);
    }
    let done = (|| {
        // Another account's rights: the app would run as that user, with their settings.
        if step == AdminStep::On {
            desktop_token()?;
        }
        let (folder, user) = (folder()?, user_of(&own_token()?)?);
        quit_running();
        let done = match step {
            AdminStep::On => make_copy(&folder, home, &user)
                .and_then(|()| run_task(&task_name(&user)))
                .inspect_err(|_| {
                    let _ = remove_copy(&folder, &user);
                }),
            AdminStep::Off | AdminStep::Remove => remove_copy(&folder, &user),
        };
        // The app runs again, whatever went wrong.
        if step == AdminStep::Off || step == AdminStep::On && done.is_err() {
            start_as_user(&home.join(EXE), &[])?;
        }
        done
    })();
    if let Err(e) = &done {
        log::error!("{}: {e}", step.flag());
    }
    done.is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_copy_belongs_to_its_home_and_version() {
        let dir = std::env::temp_dir().join(format!("kbg-admin-{}", std::process::id()));
        let (home, copy) = (dir.join("home"), dir.join("copy"));
        std::fs::create_dir_all(&home).unwrap();
        std::fs::create_dir_all(&copy).unwrap();
        std::fs::write(home.join(EXE), "one").unwrap();
        std::fs::write(copy.join(EXE), "one").unwrap();
        assert_eq!(copy_in(&copy, &home), AdminCopy::None);
        std::fs::write(copy.join(HOME_FILE), home.to_str().unwrap()).unwrap();
        assert_eq!(copy_in(&copy, &home), AdminCopy::Current);
        assert_eq!(copy_in(&copy, &dir), AdminCopy::None);
        std::fs::write(home.join(EXE), "two").unwrap();
        assert_eq!(copy_in(&copy, &home), AdminCopy::Old);
        std::fs::remove_file(copy.join(EXE)).unwrap();
        assert_eq!(copy_in(&copy, &home), AdminCopy::Old);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn arguments_are_quoted() {
        assert_eq!(quoted("--at"), "\"--at\"");
        assert_eq!(quoted(r"D:\"), r#""D:\\""#);
    }

    #[test]
    fn the_copy_is_in_program_files() {
        let folder = folder().unwrap();
        assert!(folder.is_absolute(), "{}", folder.display());
        let user = folder.file_name().unwrap().to_str().unwrap();
        assert!(user.starts_with("S-1-5-"), "{user}");
        assert_eq!(folder.parent().unwrap().file_name().unwrap(), NAME);
    }

    /// The scheduler takes the task and runs it, here with normal rights: administrator rights
    /// need the user's yes.
    #[test]
    #[ignore = "makes a scheduled task and removes it"]
    fn the_task_runs() {
        let user = user_of(&own_token().unwrap()).unwrap();
        let name = BSTR::from(format!("{NAME} test {}", std::process::id()));
        // Exits at once.
        let exe = Path::new(r"C:\Windows\System32\hostname.exe");
        register_task(
            &name,
            &task_xml(exe, &user, "LeastPrivilege"),
            // Without administrator rights the real rule would lock the test out.
            &format!("D:P(A;;FA;;;{user})(A;;FA;;;SY)"),
        )
        .unwrap();
        let ran = run_task(&name);
        // SAFETY: COM calls with strings that outlive them.
        let removed = unsafe { tasks().unwrap().DeleteTask(&name, 0) };
        println!("ran {ran:?}, removed {removed:?}");
        ran.unwrap();
        removed.unwrap();
    }
}
