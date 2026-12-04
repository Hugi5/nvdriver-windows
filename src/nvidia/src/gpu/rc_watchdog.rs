//! RC Watchdog, Xid 8 / TDR Recovery & MINION/GSP Hang Detector.
//!
//! Ported from `nvdriver/src/nvidia/src/gpu/rc_watchdog.rs` (`#![no_std]`, `#![forbid(unsafe_code)]`).

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WatchdogVerdict {
    Healthy,
    WarnStall { stalled_ms: u32 },
    TriggerXid8Rc { chid: u32, stalled_ms: u32 },
    MinionTimeout,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RcWatchdog {
    pub enabled: bool,
    pub armed: bool,
    pub interval_ms: u32,
    pub timeout_ms: u32,
    pub last_heartbeat_ms: u64,
    pub last_completed_seq: u32,
    pub active_chid: u32,
    pub minion_timeout_count: u32,
    pub rc_triggers: u32,
    pub tdr_reset_count: u32,
    pub tdr_in_progress: bool,
}

impl Default for RcWatchdog {
    fn default() -> Self {
        Self::new()
    }
}

impl RcWatchdog {
    pub const fn new() -> Self {
        Self {
            enabled: true,
            armed: false,
            interval_ms: 1000,
            timeout_ms: 8000,
            last_heartbeat_ms: 0,
            last_completed_seq: 0,
            active_chid: 0,
            minion_timeout_count: 0,
            rc_triggers: 0,
            tdr_reset_count: 0,
            tdr_in_progress: false,
        }
    }

    pub fn poll_channel(
        &mut self,
        now_ms: u64,
        chid: u32,
        completed_seq: u32,
        work_pending: bool,
    ) -> WatchdogVerdict {
        if !self.enabled || !work_pending || self.timeout_ms == 0 {
            self.armed = false;
            self.last_heartbeat_ms = now_ms;
            self.last_completed_seq = completed_seq;
            self.active_chid = chid;
            return WatchdogVerdict::Healthy;
        }
        if !self.armed || completed_seq != self.last_completed_seq || chid != self.active_chid {
            self.armed = true;
            self.last_heartbeat_ms = now_ms;
            self.last_completed_seq = completed_seq;
            self.active_chid = chid;
            return WatchdogVerdict::Healthy;
        }
        let stalled_ms = now_ms
            .saturating_sub(self.last_heartbeat_ms)
            .min(u32::MAX as u64) as u32;
        if stalled_ms >= self.timeout_ms {
            self.rc_triggers = self.rc_triggers.saturating_add(1);
            self.last_heartbeat_ms = now_ms;
            WatchdogVerdict::TriggerXid8Rc { chid, stalled_ms }
        } else if stalled_ms >= self.timeout_ms / 2 {
            WatchdogVerdict::WarnStall { stalled_ms }
        } else {
            WatchdogVerdict::Healthy
        }
    }

    pub fn begin_tdr_reset(&mut self) {
        self.tdr_in_progress = true;
        self.tdr_reset_count = self.tdr_reset_count.saturating_add(1);
        self.armed = false;
    }

    pub fn complete_tdr_restart(&mut self) {
        self.tdr_in_progress = false;
    }

    pub fn report_minion_timeout(&mut self) -> WatchdogVerdict {
        self.minion_timeout_count = self.minion_timeout_count.saturating_add(1);
        WatchdogVerdict::MinionTimeout
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn watchdog_detects_hang_and_tracks_tdr_recovery() {
        let mut wd = RcWatchdog::new();
        assert_eq!(wd.poll_channel(1000, 7, 1, true), WatchdogVerdict::Healthy);
        assert_eq!(
            wd.poll_channel(9500, 7, 1, true),
            WatchdogVerdict::TriggerXid8Rc {
                chid: 7,
                stalled_ms: 8500
            }
        );
        wd.begin_tdr_reset();
        assert!(wd.tdr_in_progress);
        assert_eq!(wd.tdr_reset_count, 1);
        wd.complete_tdr_restart();
        assert!(!wd.tdr_in_progress);
    }
}
