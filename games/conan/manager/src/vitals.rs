//! One sample of a process's vital signs. Each Windows query has its own result, so a
//! denied exit check cannot hide readable CPU or I/O counters. Progress, and so Stalled,
//! needs two samples; that belongs to the state model.

use crate::error::Result;
use crate::os::process::{Io, Process};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CpuTime {
    /// CPU time in 100 ns units.
    pub kernel: u64,
    pub user: u64,
}

#[derive(Debug)]
pub struct Vitals {
    pub cpu: Result<CpuTime>,
    pub io: Result<Io>,
    pub exited: Result<bool>,
}

impl Vitals {
    pub fn is_complete(&self) -> bool {
        self.cpu.is_ok() && self.io.is_ok() && self.exited.is_ok()
    }
}

pub fn sample(process: &Process) -> Vitals {
    Vitals {
        cpu: process.times().map(|times| CpuTime { kernel: times.kernel, user: times.user }),
        io: process.io(),
        exited: process.has_exited(),
    }
}
