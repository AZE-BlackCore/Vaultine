//! 密钥驻留保护。
//!
//! `Zeroizing<[u8; 32]>` 只是「drop 时清零」，值本身跟着结构体到处移动：
//! 一旦被 memcpy 到别处，旧位置的明文副本不在任何人的掌握里，`VirtualLock` 也没法锁。
//! 所以密钥放进固定堆地址的 `Box`，在地址稳定之后再锁页。

use zeroize::Zeroize;

/// 32 字节文件密钥（DEK）。用 `Box` 固定地址，drop 时解锁页并清零。
pub struct LockedKey {
    inner: Box<[u8; 32]>,
    locked: bool,
}

impl LockedKey {
    pub fn new(key: [u8; 32]) -> Self {
        let inner = Box::new(key);
        let locked = lock_pages((*inner).as_slice());
        Self { inner, locked }
    }

    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.inner
    }
}

impl Drop for LockedKey {
    fn drop(&mut self) {
        if self.locked {
            unlock_pages((*self.inner).as_slice());
        }
        self.inner.zeroize();
    }
}

impl std::fmt::Debug for LockedKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("LockedKey(<已隐藏>)")
    }
}

#[cfg(windows)]
mod imp {
    use std::ffi::c_void;

    #[link(name = "kernel32")]
    extern "system" {
        fn VirtualLock(lp_address: *const c_void, size: usize) -> i32;
        fn VirtualUnlock(lp_address: *const c_void, size: usize) -> i32;
    }

    pub fn lock(bytes: &[u8]) -> bool {
        // SAFETY: 指针来自仍在作用域内的 Box，长度取实际切片长度。
        unsafe { VirtualLock(bytes.as_ptr() as *const c_void, bytes.len()) != 0 }
    }

    pub fn unlock(bytes: &[u8]) {
        // SAFETY: 同 lock，地址在 drop 前一直有效。
        unsafe {
            VirtualUnlock(bytes.as_ptr() as *const c_void, bytes.len());
        }
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn lock(_bytes: &[u8]) -> bool {
        false
    }
    pub fn unlock(_bytes: &[u8]) {}
}

fn lock_pages(bytes: &[u8]) -> bool {
    imp::lock(bytes)
}

fn unlock_pages(bytes: &[u8]) {
    imp::unlock(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_clear() {
        let key = LockedKey::new([7u8; 32]);
        assert_eq!(key.as_bytes(), &[7u8; 32]);
        // VirtualLock 是否成功取决于系统配额，这里只要求不 panic、不改变语义
        drop(key);
    }

    #[test]
    fn debug_never_prints_key_material() {
        let key = LockedKey::new([9u8; 32]);
        assert_eq!(format!("{key:?}"), "LockedKey(<已隐藏>)");
    }
}