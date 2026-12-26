//! A helper process that never outlives this one: no console window, and it ends with us even
//! when we crash or are killed (a job object that closes with our last handle to it).

use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::process::{Child, Command, Stdio};

use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
    SetInformationJobObject,
};
use windows::Win32::System::Threading::CREATE_NO_WINDOW;

pub struct Helper {
    child: Child,
    job: HANDLE,
}

// SAFETY: the job handle is only used and closed by its owner; kernel handles work on any thread.
unsafe impl Send for Helper {}

impl Helper {
    /// Starts `command` with nothing connected to its input and output.
    pub fn start(mut command: Command) -> std::io::Result<Self> {
        // SAFETY: plain kernel object calls on locals; the handle is closed on drop.
        let job = unsafe {
            let job = CreateJobObjectW(None, None)?;
            let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let set = SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                (&raw const limits).cast(),
                size_of_val(&limits) as u32,
            );
            if let Err(e) = set {
                let _ = CloseHandle(job);
                return Err(e.into());
            }
            job
        };
        let child = command
            .creation_flags(CREATE_NO_WINDOW.0)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        let child = match child {
            Ok(child) => child,
            Err(e) => {
                // SAFETY: ours, not used any more.
                let _ = unsafe { CloseHandle(job) };
                return Err(e);
            }
        };
        let helper = Self { child, job };
        // SAFETY: both handles are open. Dropping `helper` on failure ends the process.
        unsafe { AssignProcessToJobObject(job, HANDLE(helper.child.as_raw_handle()))? };
        Ok(helper)
    }

    /// Whether it still runs.
    pub fn running(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }
}

impl Drop for Helper {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        // SAFETY: ours, not used after this.
        let _ = unsafe { CloseHandle(self.job) };
    }
}
