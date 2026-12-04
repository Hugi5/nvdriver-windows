//! Pure `#![no_std]`, `#![forbid(unsafe_code)]` WDDM device, allocation, context/channel,
//! paging, command submission, preemption, interrupt, child-display, and power state machine.
//!
//! Backed in-place inside `WddmAdapterContext` (NonPagedPool) in `kernel-wddm/src/dxgk.rs`
//! with zero kernel stack allocation.

use nv_win_abi::NvStatus;

pub const MAX_WDDM_DEVICES: usize = 32;
pub const MAX_WDDM_ALLOCATIONS: usize = 128;
pub const MAX_WDDM_CONTEXTS: usize = 64;

/// WDDM segment IDs matching `fill_query_segment4_header`:
/// - Segment 1: System aperture segment
/// - Segment 2: Local VRAM segment
pub const WDDM_SEGMENT_APERTURE: u32 = 1;
pub const WDDM_SEGMENT_VRAM: u32 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WddmDeviceEntry {
    pub in_use: bool,
    pub handle: u32,
    pub flags: u32,
}

impl WddmDeviceEntry {
    const fn empty() -> Self {
        Self {
            in_use: false,
            handle: 0,
            flags: 0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WddmAllocationDesc {
    pub device_handle: u32,
    pub size: u64,
    pub alignment: u32,
    pub prefer_vram: bool,
    pub width: u32,
    pub height: u32,
    pub pitch: u32,
    pub format: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WddmAllocationEntry {
    pub in_use: bool,
    pub handle: u32,
    pub device_handle: u32,
    pub size: u64,
    pub alignment: u32,
    pub segment_id: u32,
    pub width: u32,
    pub height: u32,
    pub pitch: u32,
    pub format: u32,
}

impl WddmAllocationEntry {
    const fn empty() -> Self {
        Self {
            in_use: false,
            handle: 0,
            device_handle: 0,
            size: 0,
            alignment: 0x1000,
            segment_id: WDDM_SEGMENT_VRAM,
            width: 0,
            height: 0,
            pitch: 0,
            format: 0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WddmContextEntry {
    pub in_use: bool,
    pub handle: u32,
    pub device_handle: u32,
    pub node_ordinal: u32,
    pub engine_affinity: u32,
    pub last_fence_id: u32,
    pub preempt_fence_id: u32,
}

impl WddmContextEntry {
    const fn empty() -> Self {
        Self {
            in_use: false,
            handle: 0,
            device_handle: 0,
            node_ordinal: 0,
            engine_affinity: 1,
            last_fence_id: 0,
            preempt_fence_id: 0,
        }
    }
}

/// Core WDDM miniport state machine owned per adapter.
pub struct WddmState {
    next_device_handle: u32,
    next_alloc_handle: u32,
    next_context_handle: u32,
    pub power_state: u32,
    pub interrupt_mask: u32,
    pub paging_ops_built: u64,
    pub commands_submitted: u64,
    pub virtual_commands_submitted: u64,
    pub preemptions: u64,
    pub last_completed_fence: u32,
    devices: [WddmDeviceEntry; MAX_WDDM_DEVICES],
    allocations: [WddmAllocationEntry; MAX_WDDM_ALLOCATIONS],
    contexts: [WddmContextEntry; MAX_WDDM_CONTEXTS],
}

impl WddmState {
    pub const fn new() -> Self {
        Self {
            next_device_handle: 0xD000_0001,
            next_alloc_handle: 0xA000_0001,
            next_context_handle: 0xC000_0001,
            power_state: 1, // PowerDeviceD0
            interrupt_mask: 0,
            paging_ops_built: 0,
            commands_submitted: 0,
            virtual_commands_submitted: 0,
            preemptions: 0,
            last_completed_fence: 0,
            devices: [WddmDeviceEntry::empty(); MAX_WDDM_DEVICES],
            allocations: [WddmAllocationEntry::empty(); MAX_WDDM_ALLOCATIONS],
            contexts: [WddmContextEntry::empty(); MAX_WDDM_CONTEXTS],
        }
    }

    /// Initializes a zero-filled `WddmState` in-place with zero stack allocation.
    pub fn init_zeroed(&mut self) {
        self.next_device_handle = 0xD000_0001;
        self.next_alloc_handle = 0xA000_0001;
        self.next_context_handle = 0xC000_0001;
        self.power_state = 1; // D0
    }

    #[inline(never)]
    pub fn create_device(&mut self, flags: u32) -> Result<u32, NvStatus> {
        let slot = self
            .devices
            .iter_mut()
            .find(|d| !d.in_use)
            .ok_or(NvStatus::INSUFFICIENT_RESOURCES)?;
        let handle = self.next_device_handle;
        self.next_device_handle = self.next_device_handle.wrapping_add(1);
        *slot = WddmDeviceEntry {
            in_use: true,
            handle,
            flags,
        };
        Ok(handle)
    }

    #[inline(never)]
    pub fn destroy_device(&mut self, device_handle: u32) -> NvStatus {
        let Some(dev) = self
            .devices
            .iter_mut()
            .find(|d| d.in_use && d.handle == device_handle)
        else {
            return NvStatus::OBJECT_NOT_FOUND;
        };
        *dev = WddmDeviceEntry::empty();
        for a in &mut self.allocations {
            if a.in_use && a.device_handle == device_handle {
                *a = WddmAllocationEntry::empty();
            }
        }
        for c in &mut self.contexts {
            if c.in_use && c.device_handle == device_handle {
                *c = WddmContextEntry::empty();
            }
        }
        NvStatus::OK
    }

    #[inline(never)]
    pub fn create_allocation(
        &mut self,
        desc: &WddmAllocationDesc,
    ) -> Result<WddmAllocationEntry, NvStatus> {
        if !self
            .devices
            .iter()
            .any(|d| d.in_use && d.handle == desc.device_handle)
        {
            return Err(NvStatus::INVALID_CLIENT);
        }
        let slot = self
            .allocations
            .iter_mut()
            .find(|a| !a.in_use)
            .ok_or(NvStatus::INSUFFICIENT_RESOURCES)?;
        let handle = self.next_alloc_handle;
        self.next_alloc_handle = self.next_alloc_handle.wrapping_add(1);
        let align = desc.alignment.max(0x1000);
        let aligned_size =
            (desc.size.max(0x1000).saturating_add(u64::from(align) - 1)) & !(u64::from(align) - 1);
        let entry = WddmAllocationEntry {
            in_use: true,
            handle,
            device_handle: desc.device_handle,
            size: aligned_size,
            alignment: align,
            segment_id: if desc.prefer_vram {
                WDDM_SEGMENT_VRAM
            } else {
                WDDM_SEGMENT_APERTURE
            },
            width: desc.width,
            height: desc.height,
            pitch: desc.pitch,
            format: desc.format,
        };
        *slot = entry;
        Ok(entry)
    }

    #[inline(never)]
    pub fn describe_allocation(&self, alloc_handle: u32) -> Option<WddmAllocationEntry> {
        self.allocations
            .iter()
            .find(|a| a.in_use && a.handle == alloc_handle)
            .copied()
    }

    #[inline(never)]
    pub fn destroy_allocation(&mut self, alloc_handle: u32) -> NvStatus {
        for a in &mut self.allocations {
            if a.in_use && a.handle == alloc_handle {
                *a = WddmAllocationEntry::empty();
                return NvStatus::OK;
            }
        }
        NvStatus::OBJECT_NOT_FOUND
    }

    #[inline(never)]
    pub fn create_context(
        &mut self,
        device_handle: u32,
        node_ordinal: u32,
        engine_affinity: u32,
    ) -> Result<u32, NvStatus> {
        if !self
            .devices
            .iter()
            .any(|d| d.in_use && d.handle == device_handle)
        {
            return Err(NvStatus::INVALID_CLIENT);
        }
        let slot = self
            .contexts
            .iter_mut()
            .find(|c| !c.in_use)
            .ok_or(NvStatus::INSUFFICIENT_RESOURCES)?;
        let handle = self.next_context_handle;
        self.next_context_handle = self.next_context_handle.wrapping_add(1);
        *slot = WddmContextEntry {
            in_use: true,
            handle,
            device_handle,
            node_ordinal,
            engine_affinity: engine_affinity.max(1),
            last_fence_id: 0,
            preempt_fence_id: 0,
        };
        Ok(handle)
    }

    #[inline(never)]
    pub fn destroy_context(&mut self, context_handle: u32) -> NvStatus {
        for c in &mut self.contexts {
            if c.in_use && c.handle == context_handle {
                *c = WddmContextEntry::empty();
                return NvStatus::OK;
            }
        }
        NvStatus::OBJECT_NOT_FOUND
    }

    #[inline(never)]
    pub fn record_paging_op(&mut self) {
        self.paging_ops_built = self.paging_ops_built.saturating_add(1);
    }

    #[inline(never)]
    pub fn submit_command(
        &mut self,
        context_handle: u32,
        fence_id: u32,
        is_virtual: bool,
    ) -> NvStatus {
        if let Some(ctx) = self
            .contexts
            .iter_mut()
            .find(|c| c.in_use && c.handle == context_handle)
        {
            ctx.last_fence_id = fence_id;
        }
        if is_virtual {
            self.virtual_commands_submitted = self.virtual_commands_submitted.saturating_add(1);
        } else {
            self.commands_submitted = self.commands_submitted.saturating_add(1);
        }
        self.last_completed_fence = fence_id;
        NvStatus::OK
    }

    #[inline(never)]
    pub fn preempt_command(&mut self, preempt_fence_id: u32) -> NvStatus {
        self.preemptions = self.preemptions.saturating_add(1);
        self.last_completed_fence = preempt_fence_id;
        NvStatus::OK
    }

    #[inline(never)]
    pub fn control_interrupt(&mut self, interrupt_type: u32, enable: bool) -> NvStatus {
        let bit = 1u32.checked_shl(interrupt_type & 31).unwrap_or(0);
        if enable {
            self.interrupt_mask |= bit;
        } else {
            self.interrupt_mask &= !bit;
        }
        NvStatus::OK
    }

    #[inline(never)]
    pub fn set_power_state(&mut self, device_power_state: u32) -> NvStatus {
        // Windows DEVICE_POWER_STATE: PowerDeviceD0=1 .. PowerDeviceD3=4
        if !(1..=4).contains(&device_power_state) {
            return NvStatus::INVALID_ARGUMENT;
        }
        self.power_state = device_power_state;
        NvStatus::OK
    }
}

impl Default for WddmState {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wddm_device_alloc_context_paging_submit_interrupt_lifecycle() {
        let mut st = WddmState::new();
        let dev = st.create_device(0).unwrap();
        let alloc = st
            .create_allocation(&WddmAllocationDesc {
                device_handle: dev,
                size: 0x1_2345,
                alignment: 0x10000,
                prefer_vram: true,
                width: 1920,
                height: 1080,
                pitch: 7680,
                format: 21,
            })
            .unwrap();
        assert_eq!(alloc.size, 0x2_0000);
        assert_eq!(alloc.segment_id, WDDM_SEGMENT_VRAM);
        assert_eq!(st.describe_allocation(alloc.handle), Some(alloc));

        let ctx = st.create_context(dev, 0, 1).unwrap();
        st.record_paging_op();
        assert_eq!(st.submit_command(ctx, 42, false), NvStatus::OK);
        assert_eq!(st.submit_command(ctx, 43, true), NvStatus::OK);
        assert_eq!(st.preempt_command(44), NvStatus::OK);
        assert_eq!(st.commands_submitted, 1);
        assert_eq!(st.virtual_commands_submitted, 1);
        assert_eq!(st.preemptions, 1);
        assert_eq!(st.last_completed_fence, 44);

        assert_eq!(st.control_interrupt(1, true), NvStatus::OK);
        assert_eq!(st.interrupt_mask, 1 << 1);
        assert_eq!(st.control_interrupt(1, false), NvStatus::OK);
        assert_eq!(st.interrupt_mask, 0);

        assert_eq!(st.set_power_state(4), NvStatus::OK); // D3
        assert_eq!(st.set_power_state(1), NvStatus::OK); // D0
        assert_eq!(st.set_power_state(9), NvStatus::INVALID_ARGUMENT);

        assert_eq!(st.destroy_context(ctx), NvStatus::OK);
        assert_eq!(st.destroy_allocation(alloc.handle), NvStatus::OK);
        assert_eq!(st.destroy_device(dev), NvStatus::OK);
        assert_eq!(st.describe_allocation(alloc.handle), None);
    }
}
