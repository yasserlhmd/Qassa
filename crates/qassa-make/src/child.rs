//! Programs the pack starts (`sd-cli`, acestep.cpp's) never outlive Qassa:
//! a model run can take minutes and most of the graphics card.
//!
//! - Closing the app calls [`stop_all`]: every running program is stopped,
//!   and the app waits (a little) until they have gone.
//! - On Linux each program also gets the kernel's "parent died" signal,
//!   so it goes even if Qassa is killed.
//! - On Windows each program is put in a job object that kills what is in
//!   it when Qassa's handle to it closes (Qassa ending in any way).
//! - On macOS there is no such switch: [`stop_all`] on closing is the way.

use std::process::{Child, Command};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

static CLOSING: AtomicBool = AtomicBool::new(false);
static RUNNING: AtomicUsize = AtomicUsize::new(0);

/// Whether the app is closing: running programs stop, new ones don't start.
pub fn closing() -> bool {
    CLOSING.load(Ordering::SeqCst)
}

/// How many programs run now.
pub fn running() -> usize {
    RUNNING.load(Ordering::SeqCst)
}

/// Stops every program the pack runs and waits up to `wait` for them to
/// end. True when none is left.
pub fn stop_all(wait: Duration) -> bool {
    CLOSING.store(true, Ordering::SeqCst);
    let end = Instant::now() + wait;
    while running() > 0 {
        if Instant::now() >= end {
            return false;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    true
}

/// Counts a running program while it lives.
pub(crate) struct Running(());

impl Running {
    pub(crate) fn start() -> Running {
        RUNNING.fetch_add(1, Ordering::SeqCst);
        Running(())
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        RUNNING.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Before the program starts: on Linux, it is killed when the thread that
/// started it (which waits for it to end) goes, Qassa's ending included.
pub(crate) fn prepare(cmd: &mut Command) {
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::process::CommandExt;
        // SAFETY: only prctl and getppid run between fork and exec; both are
        // async-signal-safe.
        unsafe {
            let parent = libc::getpid();
            cmd.pre_exec(move || {
                if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) != 0 {
                    return Err(std::io::Error::last_os_error());
                }
                // Qassa went before the switch was set: go now.
                if libc::getppid() != parent {
                    libc::raise(libc::SIGKILL);
                }
                Ok(())
            });
        }
    }
    #[cfg(not(target_os = "linux"))]
    let _ = cmd;
}

/// After it started: on Windows, into the job that dies with Qassa.
pub(crate) fn adopt(child: &Child) {
    #[cfg(windows)]
    windows_job::adopt(child);
    #[cfg(not(windows))]
    let _ = child;
}

#[cfg(windows)]
mod windows_job {
    use std::os::windows::io::AsRawHandle;
    use std::sync::OnceLock;
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };

    /// One job for the app's whole life; its handle closes when Qassa ends.
    fn job() -> Option<isize> {
        static JOB: OnceLock<Option<isize>> = OnceLock::new();
        *JOB.get_or_init(|| {
            // SAFETY: plain Win32 calls with a zeroed, correctly sized structure.
            unsafe {
                let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
                if job.is_null() {
                    return None;
                }
                let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
                info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                let ok = SetInformationJobObject(
                    job,
                    JobObjectExtendedLimitInformation,
                    (&info as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                    std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                );
                (ok != 0).then_some(job as isize)
            }
        })
    }

    pub(super) fn adopt(child: &std::process::Child) {
        if let Some(job) = job() {
            // SAFETY: both handles are valid while the child is ours.
            unsafe {
                AssignProcessToJobObject(job as _, child.as_raw_handle() as _);
            }
        }
    }
}

/// For tests: lets programs start again after [`stop_all`].
#[cfg(test)]
pub(crate) fn open_again() {
    CLOSING.store(false, Ordering::SeqCst);
}
