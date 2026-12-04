//! Multi-generation (Turing `TU10x`, Ampere `GA10x`, Ada Lovelace `AD10x`) SM Speed-Select
//! FP32-accumulate Tensor Core probe & opt-in full-rate unlock.
//!
//! Ported from `nvdriver/src/nvidia/src/gpu/ada_tensor_unlock.rs` (`#![no_std]`, `#![forbid(unsafe_code)]`).

use crate::gpu::MmioAccess;

pub const ARCH_TURING: u32 = 0x16;
pub const ARCH_AMPERE: u32 = 0x17;
pub const ARCH_ADA_LOVELACE: u32 = 0x19;

pub const TURING_FEAT_PLM: u32 = 0x0040_9650;
pub const TURING_SM_SPEED_SELECT_0: u32 = 0x0040_9664;
pub const TURING_SM_SPEED_SELECT_1: u32 = 0x0040_966c;

pub const ADA_FEAT_PLM: u32 = 0x0082_3804;
pub const AMP_ADA_FEAT_READOUT_1: u32 = 0x0082_3818;
pub const ADA_SM_SPEED_SELECT_0: u32 = 0x0082_381c;
pub const ADA_SM_SPEED_SELECT_1: u32 = 0x0082_3820;

pub const FEAT_READOUT_1_MASK: u32 = 0x07ff_ffff;
pub const PLM_WRITE_LEVEL0_ENABLE: u32 = 1 << 4;
pub const SS0_FULL_RATE: u32 = 0x8888_8888;
pub const SS1_FULL_RATE: u32 = 0x0000_0008;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpeedSelectLayout {
    pub plm: u32,
    pub ss0: u32,
    pub ss1: u32,
    pub readout: Option<u32>,
}

impl SpeedSelectLayout {
    pub const fn for_arch(arch: u32) -> Option<Self> {
        match arch {
            ARCH_TURING => Some(Self {
                plm: TURING_FEAT_PLM,
                ss0: TURING_SM_SPEED_SELECT_0,
                ss1: TURING_SM_SPEED_SELECT_1,
                readout: None,
            }),
            ARCH_AMPERE | ARCH_ADA_LOVELACE => Some(Self {
                plm: ADA_FEAT_PLM,
                ss0: ADA_SM_SPEED_SELECT_0,
                ss1: ADA_SM_SPEED_SELECT_1,
                readout: Some(AMP_ADA_FEAT_READOUT_1),
            }),
            _ => None,
        }
    }
}

#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TensorFp32Rate {
    Unknown = 0,
    Half = 1,
    Full = 2,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpeedSelectProbe {
    pub arch: u32,
    pub rate: TensorFp32Rate,
    pub plm: u32,
    pub ss0: u32,
    pub ss1: u32,
    pub readout: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AdaUnlockStatus {
    Unlocked {
        ss0_before: u32,
        ss0_after: u32,
        ss1_before: u32,
        ss1_after: u32,
    },
    AlreadyUnlocked,
    PlmLocked {
        plm: u32,
    },
    UnsupportedArch {
        arch: u32,
    },
    BusError,
}

const fn is_bad_read(v: u32) -> bool {
    v == u32::MAX || (v & 0xfff0_0000) == 0xbad0_0000
}

/// Strictly read-only probe of current FP32-accumulate Tensor Core rate.
pub fn probe_tensor_speed_select(boot42: u32, io: &impl MmioAccess) -> SpeedSelectProbe {
    let arch = (boot42 >> 24) & 0x3f;
    let Some(layout) = SpeedSelectLayout::for_arch(arch) else {
        return SpeedSelectProbe {
            arch,
            rate: TensorFp32Rate::Unknown,
            plm: 0,
            ss0: 0,
            ss1: 0,
            readout: 0,
        };
    };
    let plm = io.read32(layout.plm);
    let ss0 = io.read32(layout.ss0);
    let ss1 = io.read32(layout.ss1);
    let readout = layout.readout.map_or(0, |r| io.read32(r));
    if is_bad_read(plm) || is_bad_read(ss0) || is_bad_read(ss1) {
        return SpeedSelectProbe {
            arch,
            rate: TensorFp32Rate::Unknown,
            plm,
            ss0,
            ss1,
            readout,
        };
    }
    let full = if layout.readout.is_some() && !is_bad_read(readout) {
        (readout & FEAT_READOUT_1_MASK) == 0
    } else {
        ss0 == SS0_FULL_RATE && ss1 == SS1_FULL_RATE
    };
    SpeedSelectProbe {
        arch,
        rate: if full {
            TensorFp32Rate::Full
        } else {
            TensorFp32Rate::Half
        },
        plm,
        ss0,
        ss1,
        readout,
    }
}

/// Attempts opt-in full-rate SM speed-select unlock when Level-0 PLM writes are permitted.
pub fn try_unlock_tensor_speed_select(boot42: u32, io: &mut impl MmioAccess) -> AdaUnlockStatus {
    let arch = (boot42 >> 24) & 0x3f;
    let Some(layout) = SpeedSelectLayout::for_arch(arch) else {
        return AdaUnlockStatus::UnsupportedArch { arch };
    };
    let probe = probe_tensor_speed_select(boot42, io);
    if probe.rate == TensorFp32Rate::Unknown {
        return AdaUnlockStatus::BusError;
    }
    if probe.rate == TensorFp32Rate::Full {
        return AdaUnlockStatus::AlreadyUnlocked;
    }
    if (probe.plm & PLM_WRITE_LEVEL0_ENABLE) == 0 {
        return AdaUnlockStatus::PlmLocked { plm: probe.plm };
    }
    io.write32(layout.ss0, SS0_FULL_RATE);
    io.write32(layout.ss1, SS1_FULL_RATE);
    let ss0_after = io.read32(layout.ss0);
    let ss1_after = io.read32(layout.ss1);
    if is_bad_read(ss0_after) || is_bad_read(ss1_after) {
        return AdaUnlockStatus::BusError;
    }
    AdaUnlockStatus::Unlocked {
        ss0_before: probe.ss0,
        ss0_after,
        ss1_before: probe.ss1,
        ss1_after,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct MockAda {
        plm: u32,
        ss0: u32,
        ss1: u32,
        readout: u32,
    }
    impl MmioAccess for MockAda {
        fn read32(&self, offset: u32) -> u32 {
            match offset {
                ADA_FEAT_PLM => self.plm,
                ADA_SM_SPEED_SELECT_0 => self.ss0,
                ADA_SM_SPEED_SELECT_1 => self.ss1,
                AMP_ADA_FEAT_READOUT_1 => self.readout,
                _ => 0,
            }
        }
        fn write32(&mut self, offset: u32, value: u32) {
            match offset {
                ADA_SM_SPEED_SELECT_0 => self.ss0 = value,
                ADA_SM_SPEED_SELECT_1 => self.ss1 = value,
                _ => {}
            }
        }
    }

    #[test]
    fn ada_tensor_unlock_writes_when_plm_open_and_respects_lock() {
        let ad102 = (ARCH_ADA_LOVELACE << 24) | (0x2 << 20);
        let mut locked = MockAda {
            plm: 0,
            ss0: 0,
            ss1: 0,
            readout: 0x1,
        };
        assert_eq!(
            try_unlock_tensor_speed_select(ad102, &mut locked),
            AdaUnlockStatus::PlmLocked { plm: 0 }
        );

        let mut open = MockAda {
            plm: PLM_WRITE_LEVEL0_ENABLE,
            ss0: 0,
            ss1: 0,
            readout: 0x1,
        };
        assert_eq!(
            try_unlock_tensor_speed_select(ad102, &mut open),
            AdaUnlockStatus::Unlocked {
                ss0_before: 0,
                ss0_after: SS0_FULL_RATE,
                ss1_before: 0,
                ss1_after: SS1_FULL_RATE,
            }
        );
    }
}
