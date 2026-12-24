//! The machine's CPU time, all cores together: for how busy the whole PC is, beside the server's
//! own share (the Logs screen's status bar, as Funcom's launcher shows "System Load").

use windows_sys::Win32::Foundation::FILETIME;
use windows_sys::Win32::System::Threading::GetSystemTimes;

use super::last_error;
use crate::error::{Error, Result};

/// CPU time since the machine started, in 100 ns units, summed over every core. Kernel time
/// includes idle time, as Windows reports it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SystemTimes {
    pub idle: u64,
    pub kernel: u64,
    pub user: u64,
}

pub fn system_times() -> Result<SystemTimes> {
    let (mut idle, mut kernel, mut user) = (FILETIME::default(), FILETIME::default(), FILETIME::default());
    // SAFETY: three valid out-pointers.
    if unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user) } == 0 {
        return Err(Error::os("GetSystemTimes", last_error()));
    }
    let ticks = |time: FILETIME| u64::from(time.dwHighDateTime) << 32 | u64::from(time.dwLowDateTime);
    Ok(SystemTimes { idle: ticks(idle), kernel: ticks(kernel), user: ticks(user) })
}

/// How busy the machine was between two readings, as a percentage of all its cores; None when
/// no time passed between them.
pub fn busy_percent(before: SystemTimes, after: SystemTimes) -> Option<f64> {
    let total = after.kernel.saturating_sub(before.kernel) + after.user.saturating_sub(before.user);
    let idle = after.idle.saturating_sub(before.idle);
    (total > 0).then(|| total.saturating_sub(idle) as f64 * 100.0 / total as f64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn busy_is_what_wasnt_idle() {
        let before = SystemTimes { idle: 100, kernel: 200, user: 100 };
        assert_eq!(busy_percent(before, SystemTimes { idle: 175, kernel: 300, user: 100 }), Some(25.0), "75 of 100 idle");
        assert_eq!(busy_percent(before, before), None, "no time passed");
        assert!(system_times().is_ok());
    }
}
