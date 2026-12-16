//! The memory of the programs that see the user's password kept to themselves (ADR 0023, lot
//! D-25k, amended by lot Q-293): the lock screen, the login screen and the password sheet.
//!
//! SherlockOS sets `kernel.yama.ptrace_scope` to 0, as Fedora and the gaming systems built on
//! it (Bazzite, Nobara) do: Wine and Proton, their launchers and anti-cheats read and write the
//! memory of processes that are not their descendants, and scope 1 broke them (lot Q-293). These
//! programs protect themselves instead: a process that is not dumpable can neither be traced
//! nor have its `/proc/<pid>/mem` opened, `process_vm_readv` nor `pidfd_getfd` used on it, by a
//! process of the same user without `CAP_SYS_PTRACE` in the initial namespace, whatever Yama
//! says (`__ptrace_may_access` in `kernel/ptrace.c`: the dumpable check comes after the user
//! check and before the security modules).
//!
//! Packaged, their files are not readable by the user (mode 0711, `distro/packages`): the kernel
//! then makes them not dumpable from the `execve` on (`would_dump` in `fs/exec.c`), before
//! their first instruction. [`keep`] is the same for a program built by hand, a moment later,
//! and says whether something traced the program before it.

use std::io;

/// What [`keep`] found.
#[derive(Debug, thiserror::Error)]
pub enum Problem {
    /// The kernel refused `PR_SET_DUMPABLE` or `RLIMIT_CORE`.
    #[error("the memory could not be made private: {0}")]
    Prctl(io::Error),
    /// A process traced this one before its memory was closed: it may still read it.
    #[error("traced by the process {0} before its memory was closed")]
    Traced(u32),
}

/// Makes this process not dumpable: no other process of the user may trace it, read or write
/// its memory, and no core dump of it is written (`RLIMIT_CORE` at 0 too: the password passes
/// there). Then checks that no tracer attached before: a tracer keeps its hold when the process
/// becomes not dumpable. `execve` makes the programs it starts dumpable again.
pub fn keep() -> Result<(), Problem> {
    // SAFETY: prctl with integer arguments only, on the calling process.
    if unsafe { libc::prctl(libc::PR_SET_DUMPABLE, 0, 0, 0, 0) } != 0 {
        return Err(Problem::Prctl(io::Error::last_os_error()));
    }
    let none = libc::rlimit {
        rlim_cur: 0,
        rlim_max: 0,
    };
    // SAFETY: `none` is a valid rlimit that outlives the call.
    if unsafe { libc::setrlimit(libc::RLIMIT_CORE, &none) } != 0 {
        return Err(Problem::Prctl(io::Error::last_os_error()));
    }
    match tracer(&std::fs::read_to_string("/proc/self/status").unwrap_or_default()) {
        Some(pid) => Err(Problem::Traced(pid)),
        None => Ok(()),
    }
}

/// Whether this process is dumpable (`PR_GET_DUMPABLE`): for the tests and the logs.
pub fn dumpable() -> bool {
    // SAFETY: prctl with integer arguments only, on the calling process.
    unsafe { libc::prctl(libc::PR_GET_DUMPABLE, 0, 0, 0, 0) == 1 }
}

/// The process tracing the one whose `/proc/<pid>/status` is `status`, if any.
pub fn tracer(status: &str) -> Option<u32> {
    status
        .lines()
        .find_map(|line| line.strip_prefix("TracerPid:"))
        .and_then(|pid| pid.trim().parse().ok())
        .filter(|&pid| pid != 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tracer_is_read_from_the_status() {
        let status = "Name:\tlock\nState:\tS (sleeping)\nTracerPid:\t0\nUid:\t1000\n";
        assert_eq!(tracer(status), None);
        assert_eq!(tracer("Name:\tlock\nTracerPid:\t4242\n"), Some(4242));
        assert_eq!(tracer(""), None);
        assert_eq!(tracer("TracerPid:\tnope\n"), None);
    }

    /// In a child process of its own, so the test binary stays open to the others: once kept,
    /// even its parent, of the same user, can no longer open its memory.
    #[test]
    fn a_kept_process_is_closed_to_the_others() {
        use std::os::unix::fs::MetadataExt;

        let mut ends = [0; 2];
        // SAFETY: `ends` holds the two descriptors pipe(2) writes.
        assert_eq!(unsafe { libc::pipe(ends.as_mut_ptr()) }, 0);
        // SAFETY: the child calls prctl, setrlimit and reads its status, writes one byte and
        // waits to be killed; it never returns into the test harness.
        let child = unsafe { libc::fork() };
        assert!(child >= 0);
        if child == 0 {
            let answer: u8 = match keep() {
                Ok(()) if !dumpable() => b'k',
                _ => b'x',
            };
            // SAFETY: one byte from a valid buffer on the pipe's writing end; then the child
            // sleeps until the parent kills it.
            unsafe {
                libc::write(ends[1], (&answer as *const u8).cast(), 1);
                loop {
                    libc::pause();
                }
            }
        }
        let mut answer = 0u8;
        // SAFETY: one byte into a valid buffer, from the pipe's reading end.
        let read = unsafe { libc::read(ends[0], (&mut answer as *mut u8).cast(), 1) };
        let mem = std::fs::File::open(format!("/proc/{child}/mem"));
        let owner = std::fs::metadata(format!("/proc/{child}/environ")).map(|m| m.uid());
        // SAFETY: kills and reaps the child forked above.
        unsafe {
            libc::kill(child, libc::SIGKILL);
            libc::waitpid(child, std::ptr::null_mut(), 0);
            libc::close(ends[0]);
            libc::close(ends[1]);
        }
        assert_eq!((read, answer), (1, b'k'), "the child made itself private");
        assert!(dumpable(), "the parent stays dumpable");
        // SAFETY: no argument, no failure.
        if unsafe { libc::geteuid() } == 0 {
            // root holds CAP_SYS_PTRACE: the memory is closed to the user's processes only.
            return;
        }
        let error = mem.expect_err("the parent opened the memory of a private child");
        assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
        assert_eq!(owner.ok(), Some(0), "its /proc files belong to root");
    }
}
