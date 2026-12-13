//! Denormal (subnormal) flushing.
//!
//! A reverb tail decays exponentially toward zero forever, so its state inevitably
//! enters the subnormal range (|x| < ~1.18e-38 for f32). On x86 the FPU handles those
//! in microcode, costing on the order of a hundred cycles per operation, which can make
//! a reverb an order of magnitude slower *on silence* than on signal.
//!
//! The fix is to set FTZ (flush-to-zero on output) and DAZ (denormals-are-zero on
//! input) in MXCSR for the duration of the audio callback, then restore the caller's
//! value. Plugin hosts assume their own MXCSR state survives a `process` call, hence
//! the guard rather than a one-shot setter.
//!
//! Inline `stmxcsr`/`ldmxcsr` is used instead of `_mm_getcsr`/`_mm_setcsr` because
//! those intrinsics are deprecated.

/// Sets FTZ+DAZ on construction and restores the previous MXCSR on drop.
///
/// ```no_run
/// # use reverb_core::DenormalGuard;
/// let _guard = DenormalGuard::new();
/// // ... audio processing ...
/// ```
#[derive(Debug)]
pub struct DenormalGuard {
    #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
    saved: u32,
}

#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
mod imp {
    /// Flush-to-zero.
    pub const FTZ: u32 = 1 << 15; // 1 * 2 ** 15
    /// Denormals-are-zero.
    pub const DAZ: u32 = 1 << 6; // 1 * 2 ** 6

    #[inline]
    pub fn get_mxcsr() -> u32 {
        let mut v: u32 = 0;
        // SAFETY: `stmxcsr` writes 4 bytes to the given address; `v` is a live u32.
        unsafe {
            core::arch::asm!(
                "stmxcsr [{ptr}]",
                ptr = in(reg) core::ptr::addr_of_mut!(v),
                options(nostack, preserves_flags),
            );
        }
        v
    }

    #[inline]
    pub fn set_mxcsr(v: u32) {
        // SAFETY: `ldmxcsr` reads 4 bytes from the given address; `v` is a live u32.
        // Only the FTZ/DAZ/rounding/mask bits are touched by callers in this crate.
        unsafe {
            core::arch::asm!(
                "ldmxcsr [{ptr}]",
                ptr = in(reg) core::ptr::addr_of!(v),
                options(nostack, preserves_flags),
            );
        }
    }
}

impl DenormalGuard {
    #[inline]
    pub fn new() -> Self {
        #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
        {
            let saved = imp::get_mxcsr();
            imp::set_mxcsr(saved | imp::FTZ | imp::DAZ);
            Self { saved }
        }
        #[cfg(not(any(target_arch = "x86", target_arch = "x86_64")))]
        {
            // aarch64 has FZ in FPCR; not wired up because nothing here targets it yet.
            Self {}
        }
    }

    /// Whether denormal flushing is currently active. Diagnostic only.
    pub fn is_active() -> bool {
        #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
        {
            imp::get_mxcsr() & (imp::FTZ | imp::DAZ) == (imp::FTZ | imp::DAZ)
        }
        #[cfg(not(any(target_arch = "x86", target_arch = "x86_64")))]
        {
            false
        }
    }
}

impl Default for DenormalGuard {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for DenormalGuard {
    #[inline]
    fn drop(&mut self) {
        #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
        imp::set_mxcsr(self.saved);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
    fn guard_sets_and_restores() {
        let before = imp::get_mxcsr();
        {
            let _g = DenormalGuard::new();
            assert!(DenormalGuard::is_active());
        }
        assert_eq!(imp::get_mxcsr(), before);
    }

    #[test]
    #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
    fn flushes_subnormals() {
        let _g = DenormalGuard::new();
        let tiny = f32::from_bits(1); // smallest positive subnormal
                                      // Reading through a black box so the result is not constant-folded by rustc,
                                      // which does not model MXCSR.
        let x = std::hint::black_box(tiny);
        let y = std::hint::black_box(1.0f32);
        assert_eq!(x * y, 0.0);
    }
}
