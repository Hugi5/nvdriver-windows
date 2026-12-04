//! HDCP 1.x / 2.2 Content Protection Offload (`SEC2` / `DPU`).
//!
//! Ported from `nvdriver/src/nvidia/src/gpu/hdcp.rs` (`#![no_std]`, `#![forbid(unsafe_code)]`).

use nv_win_abi::NvStatus;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HdcpVersion {
    None,
    Hdcp1x,
    Hdcp22,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HdcpHeadSession {
    pub version: HdcpVersion,
    pub authenticated: bool,
    pub encryption_enabled: bool,
    pub bksv: [u8; 5],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HdcpController {
    pub skip_hdcp22_init: bool,
    pub keys_decrypted: bool,
    pub heads: [HdcpHeadSession; 4],
}

impl Default for HdcpController {
    fn default() -> Self {
        Self::new()
    }
}

impl HdcpController {
    pub const fn new() -> Self {
        Self {
            skip_hdcp22_init: false,
            keys_decrypted: false,
            heads: [HdcpHeadSession {
                version: HdcpVersion::None,
                authenticated: false,
                encryption_enabled: false,
                bksv: [0; 5],
            }; 4],
        }
    }

    pub fn load_decrypted_keys(&mut self, key_valid: bool) -> NvStatus {
        if !key_valid {
            return NvStatus::INVALID_DATA;
        }
        self.keys_decrypted = true;
        NvStatus::OK
    }

    pub fn authenticate_head(&mut self, head: u8, version: HdcpVersion, bksv: [u8; 5]) -> NvStatus {
        let idx = head as usize;
        if idx >= self.heads.len() || !self.keys_decrypted {
            return NvStatus::STATE_IN_USE;
        }
        if version == HdcpVersion::None {
            return NvStatus::INVALID_ARGUMENT;
        }
        if version == HdcpVersion::Hdcp22 && self.skip_hdcp22_init {
            return NvStatus::NOT_SUPPORTED;
        }
        if version == HdcpVersion::Hdcp1x {
            let ones: u32 = bksv.iter().map(|b| b.count_ones()).sum();
            if ones != 20 {
                return NvStatus::INVALID_DATA;
            }
        }
        self.heads[idx] = HdcpHeadSession {
            version,
            authenticated: true,
            encryption_enabled: true,
            bksv,
        };
        NvStatus::OK
    }
}
