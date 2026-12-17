//! Denormal (subnormal) flushing, on both architectures this project builds for.
//!
//! A reverb tail decays exponentially toward zero forever, so its state inevitably
//! enters the subnormal range (|x| < ~1.18e-38 for f32). Where the hardware hands those
//! to microcode the cost is on the order of a hundred cycles per operation, which can
//! make a reverb far slower *on silence* than on signal. What it costs here is measured
//! rather than assumed; `dsp-core/README.md` carries the figure per architecture.
//!
//! The control register differs and the idea does not. On x86-64 it is MXCSR, with FTZ
//! flushing a subnormal result and DAZ treating a subnormal operand as zero; on AArch64
//! it is FPCR, whose single FZ bit does both, with FZ16 the same for half precision.
//! Either way the register is set for the duration of the audio callback and the
//! caller's value put back, because a plugin host assumes its own rounding and flushing
//! survive a `process` call. Hence a guard and not a one-shot setter.
//!
//! The registers are read and written with inline `mrs`/`msr` and `stmxcsr`/`ldmxcsr`.
//! On x86-64 that is in place of `_mm_getcsr`/`_mm_setcsr`, which are deprecated; on
//! AArch64 there is no intrinsic for FPCR at all on stable.

/// Sets flush-to-zero on construction and restores the previous control word on drop.
///
/// ```no_run
/// # use dsp_core::DenormalGuard;
/// let _guard = DenormalGuard::new();
/// // ... audio processing ...
/// ```
#[derive(Debug)]
pub struct DenormalGuard {
    #[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
    saved: imp::Control,
}

#[cfg(target_arch = "x86_64")]
mod imp {
    /// MXCSR is 32 bits.
    pub type Control = u32;

    /// Flush a subnormal result to zero.
    const FTZ: Control = 1 << 15; // 1 * 2 ** 15
    /// Treat a subnormal operand as zero.
    const DAZ: Control = 1 << 6; // 1 * 2 ** 6

    /// What the guard sets, and what [`super::DenormalGuard::is_active`] looks for.
    pub const FLUSH: Control = FTZ | DAZ;

    #[inline]
    pub fn read() -> Control {
        let mut v: Control = 0;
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
    pub fn write(v: Control) {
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

#[cfg(target_arch = "aarch64")]
mod imp {
    /// FPCR is read and written as a 64-bit system register, though only its low word is
    /// defined.
    pub type Control = u64;

    /// Flush subnormals to zero, operands and results alike. One bit does what FTZ and
    /// DAZ do separately on x86-64.
    const FZ: Control = 1 << 24; // 1 * 2 ** 24
    /// The same for half precision, which is a distinct bit and off by default.
    const FZ16: Control = 1 << 19; // 1 * 2 ** 19

    /// What the guard sets, and what [`super::DenormalGuard::is_active`] looks for.
    pub const FLUSH: Control = FZ | FZ16;

    #[inline]
    pub fn read() -> Control {
        let v: Control;
        // SAFETY: `mrs` from FPCR reads a system register the caller is always permitted
        // to read at EL0, and writes it to a general-purpose register.
        unsafe {
            core::arch::asm!(
                "mrs {v}, fpcr",
                v = out(reg) v,
                options(nomem, nostack, preserves_flags),
            );
        }
        v
    }

    #[inline]
    pub fn write(v: Control) {
        // SAFETY: `msr` to FPCR writes rounding and flushing control for this thread
        // only. The value written is one previously read from it, with at most the flush
        // bits set.
        unsafe {
            core::arch::asm!(
                "msr fpcr, {v}",
                v = in(reg) v,
                options(nomem, nostack, preserves_flags),
            );
        }
    }
}

impl DenormalGuard {
    #[inline]
    pub fn new() -> Self {
        #[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
        {
            let saved = imp::read();
            imp::write(saved | imp::FLUSH);
            Self { saved }
        }
        #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
        {
            Self {}
        }
    }

    /// Whether denormal flushing is currently active. Diagnostic only.
    pub fn is_active() -> bool {
        #[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
        {
            imp::read() & imp::FLUSH == imp::FLUSH
        }
        #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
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
        #[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
        imp::write(self.saved);
    }
}

// Both of these read the control register, so the module is the half of the guard that
// has one.
#[cfg(all(test, any(target_arch = "x86_64", target_arch = "aarch64")))]
mod tests {
    use super::*;

    #[test]
    fn guard_sets_and_restores() {
        let before = imp::read();
        {
            let _g = DenormalGuard::new();
            assert!(DenormalGuard::is_active());
        }
        assert_eq!(imp::read(), before);
    }

    #[test]
    fn flushes_subnormals() {
        let _g = DenormalGuard::new();
        let tiny = f32::from_bits(1); // smallest positive subnormal
                                      // Reading through a black box so the result is not constant-folded by rustc,
                                      // which does not model the control register.
        let x = std::hint::black_box(tiny);
        let y = std::hint::black_box(1.0f32);
        assert_eq!(x * y, 0.0);
    }
}
