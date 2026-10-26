//! The system clock: the time now, and a UTC moment as the local wall clock showed it.

use windows_sys::Win32::Foundation::{FILETIME, SYSTEMTIME};
use windows_sys::Win32::System::SystemInformation::GetSystemTimePreciseAsFileTime;
use windows_sys::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};

use super::last_error;
use crate::error::{Error, Result};

/// Now, as FILETIME ticks: 100 ns since 1601-01-01 UTC.
pub fn now() -> u64 {
    let mut now = FILETIME::default();
    // SAFETY: a valid out-pointer; the call can't fail.
    unsafe { GetSystemTimePreciseAsFileTime(&mut now) };
    u64::from(now.dwHighDateTime) << 32 | u64::from(now.dwLowDateTime)
}

/// The local wall-clock parts of a UTC moment, under the time-zone rules for its own date:
/// (year, month, day, hour, minute, second).
pub fn local_parts(ticks: u64) -> Result<(u16, u16, u16, u16, u16, u16)> {
    let utc = FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 };
    let mut utc_parts = SYSTEMTIME::default();
    // SAFETY: valid in and out pointers.
    if unsafe { FileTimeToSystemTime(&utc, &mut utc_parts) } == 0 {
        return Err(Error::os("FileTimeToSystemTime", last_error()));
    }
    let mut local = SYSTEMTIME::default();
    // SAFETY: a null zone means the current one, applied with the rules for that date.
    if unsafe { SystemTimeToTzSpecificLocalTime(std::ptr::null(), &utc_parts, &mut local) } == 0 {
        return Err(Error::os("SystemTimeToTzSpecificLocalTime", last_error()));
    }
    Ok((local.wYear, local.wMonth, local.wDay, local.wHour, local.wMinute, local.wSecond))
}
