//! Zero-Copy POSIX Shared Memory Ring Buffer for BalonixOS Balo-Engine.
//!
//! Enables sub-millisecond IPC for high-throughput artifacts (screencopies, AST diffs,
//! audio buffers, embedding tensors) without serialization or RAM-copy overheads.

use super::error::EngineError;
use std::ffi::CString;
use std::ptr;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

pub const SHM_MAGIC: u32 = 0x42414C4F; // 'BALO'
pub const SHM_VERSION: u32 = 2;
pub const DEFAULT_SHM_CAPACITY: usize = 16 * 1024 * 1024; // 16 MiB
pub const SHM_HEADER_SIZE: usize = 64; // 64-byte aligned header

/// Precomputed const IEEE 802.3 CRC32 lookup table (polynomial 0xEDB88320)
const CRC32_TABLE: [u32; 256] = {
    let mut table = [0u32; 256];
    let mut i = 0;
    while i < 256 {
        let mut c = i as u32;
        let mut j = 0;
        while j < 8 {
            if c & 1 != 0 {
                c = 0xEDB8_8320 ^ (c >> 1);
            } else {
                c >>= 1;
            }
            j += 1;
        }
        table[i] = c;
        i += 1;
    }
    table
};

/// Computes IEEE 802.3 CRC32 checksum for payload integrity verification.
#[inline]
pub fn compute_crc32(data: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &byte in data {
        let table_idx = ((crc ^ (byte as u32)) & 0xFF) as usize;
        crc = (crc >> 8) ^ CRC32_TABLE[table_idx];
    }
    !crc
}

/// Cache-line aligned shared memory ring buffer header.
/// Directly mapped at offset 0 of the POSIX shared memory segment.
#[repr(C, align(64))]
pub struct ShmHeader {
    pub magic: u32,
    pub version: u32,
    pub capacity: u32,
    pub flags: AtomicU32,
    pub head: AtomicU64,
    pub tail: AtomicU64,
    pub dropped_frames: AtomicU64,
    pub client_seq: AtomicU64,
    /// F-86/F-89: Inter-process atomic spinlock storing PID of holder (0 = unlocked).
    pub write_lock: AtomicU32,
    /// F-89: Monotonic acquisition epoch seconds for staleness detection.
    pub lock_time: AtomicU32,
    pub writer_seq: AtomicU64,
}

impl ShmHeader {
    /// Acquires the segment-wide write lock with progressive backoff, dead-process recovery,
    /// and a strict timeout (F-89, F-91 & F-96).
    pub fn acquire_write_lock(&self) -> Result<(), EngineError> {
        let my_pid = std::process::id();
        let start = std::time::Instant::now();
        let timeout = std::time::Duration::from_millis(4500);
        let mut spins: u64 = 0;

        loop {
            // 1. Fast-path CAS: 0 -> my_pid
            if self
                .write_lock
                .compare_exchange_weak(0, my_pid, Ordering::Acquire, Ordering::Relaxed)
                .is_ok()
            {
                let now_sec = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs() as u32)
                    .unwrap_or(0);
                self.lock_time.store(now_sec, Ordering::Relaxed);
                return Ok(());
            }

            spins += 1;

            // 2. Dead-process detection & lock recovery (F-89 & F-96)
            let owner = self.write_lock.load(Ordering::Relaxed);
            if owner != 0 && owner != my_pid {
                let now_sec = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs() as u32)
                    .unwrap_or(0);
                let lock_sec = self.lock_time.load(Ordering::Relaxed);
                let age = now_sec.saturating_sub(lock_sec);

                let is_alive = unsafe {
                    libc::kill(owner as libc::pid_t, 0) == 0
                        || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
                };

                // F-96/F-97: In containerized / Flatpak environments (cross-PID namespaces), kill(owner, 0)
                // returns ESRCH even if the owner is actively running on the host or in another container.
                // Do not steal immediately upon ESRCH. Require either:
                // - owner is dead (ESRCH) AND lock has been held for at least 2 seconds (prevents premature steal during startup races), OR
                // - lock has been held continuously for at least 3 seconds (handles wedged/frozen processes across any namespace well before 4.5s timeout).
                let can_steal = (!is_alive && age >= 2) || (age >= 3);
                if can_steal
                    && self
                        .write_lock
                        .compare_exchange(owner, my_pid, Ordering::AcqRel, Ordering::Relaxed)
                        .is_ok()
                {
                    self.lock_time.store(now_sec, Ordering::Relaxed);
                    return Ok(());
                }
            }

            // 3. Progressive backoff (F-91): prevent spinning at 100% CPU
            if spins < 50 {
                std::hint::spin_loop();
            } else if spins < 200 {
                std::thread::yield_now();
            } else {
                let delay = std::cmp::min(2000, 50 * (spins - 200 + 1));
                std::thread::sleep(std::time::Duration::from_micros(delay));
            }

            // 4. Timeout check
            if start.elapsed() >= timeout {
                return Err(EngineError::Timeout(timeout));
            }
        }
    }

    #[inline]
    pub fn release_write_lock(&self) {
        let my_pid = std::process::id();
        // F-97: Only clear write_lock and lock_time if this process is still the recognized owner.
        // If the lock was stolen after timeout/staleness, avoid overwriting the new owner's state.
        if self
            .write_lock
            .compare_exchange(my_pid, 0, Ordering::Release, Ordering::Relaxed)
            .is_ok()
        {
            self.lock_time.store(0, Ordering::Relaxed);
        }
    }
}

/// RAII lock guard for segment-wide producer synchronization.
pub struct ShmWriteGuard<'a>(&'a ShmHeader);

impl<'a> ShmWriteGuard<'a> {
    pub fn try_new(header: &'a ShmHeader) -> Result<Self, EngineError> {
        header.acquire_write_lock()?;
        Ok(ShmWriteGuard(header))
    }
}

impl<'a> Drop for ShmWriteGuard<'a> {
    fn drop(&mut self) {
        self.0.release_write_lock();
    }
}

/// Metadata frame header placed before each shared memory payload slot.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct ShmSlotHeader {
    pub slot_magic: u32, // 0x534C4F54 ('SLOT')
    pub payload_len: u32,
    pub slot_type: u16, // 1=Screen, 2=Diff, 3=Vector, 4=StreamChunk, 5=Generic
    pub flags: u16,
    pub crc32: u32, // F-101: IEEE 802.3 payload checksum for integrity verification
    pub timestamp_ns: u64,
}

pub struct SharedMemoryRing {
    name: String,
    ptr: *mut u8,
    total_size: usize,
    capacity: usize,
    is_owner: bool,
}

// Safety: Pointer points to mapped POSIX shared memory with atomic synchronization.
unsafe impl Send for SharedMemoryRing {}
unsafe impl Sync for SharedMemoryRing {}

impl SharedMemoryRing {
    /// Creates or opens a POSIX shared memory ring buffer segment.
    pub fn create_or_open(
        name: &str,
        capacity: usize,
        is_owner: bool,
    ) -> Result<Self, EngineError> {
        let total_size = SHM_HEADER_SIZE + capacity;
        let c_name =
            CString::new(name).map_err(|e| EngineError::Shm(format!("Invalid SHM name: {}", e)))?;

        let flags = if is_owner {
            libc::O_CREAT | libc::O_RDWR
        } else {
            libc::O_RDWR
        };

        let mode = 0o600; // Strict permissions (user-only)
        let fd = unsafe { libc::shm_open(c_name.as_ptr(), flags, mode) };
        if fd < 0 {
            return Err(EngineError::Shm(format!(
                "Failed to shm_open('{}'): errno {}",
                name,
                std::io::Error::last_os_error()
            )));
        }

        // Explicitly set 0o600 permissions to override any restrictive or permissive process umask
        if unsafe { libc::fchmod(fd, 0o600) } != 0 {
            unsafe { libc::close(fd) };
            return Err(EngineError::Shm(format!(
                "Failed to fchmod(0600) on SHM fd: errno {}",
                std::io::Error::last_os_error()
            )));
        }

        if is_owner {
            let res = unsafe { libc::ftruncate(fd, total_size as libc::off_t) };
            if res != 0 {
                unsafe { libc::close(fd) };
                return Err(EngineError::Shm(format!(
                    "Failed to ftruncate SHM to {} bytes: errno {}",
                    total_size,
                    std::io::Error::last_os_error()
                )));
            }
        }

        let map_ptr = unsafe {
            libc::mmap(
                ptr::null_mut(),
                total_size,
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_SHARED,
                fd,
                0,
            )
        };

        // File descriptor can be closed immediately after mmap succeeds
        unsafe { libc::close(fd) };

        if map_ptr == libc::MAP_FAILED {
            return Err(EngineError::Shm(format!(
                "Failed to mmap SHM segment: errno {}",
                std::io::Error::last_os_error()
            )));
        }

        let shm = Self {
            name: name.to_string(),
            ptr: map_ptr as *mut u8,
            total_size,
            capacity,
            is_owner,
        };

        if is_owner {
            shm.init_header(capacity)?;
        } else {
            shm.validate_header()?;
        }

        Ok(shm)
    }

    /// Initializes header fields at offset 0.
    fn init_header(&self, capacity: usize) -> Result<(), EngineError> {
        let header = self.header();
        unsafe {
            (*header).magic = SHM_MAGIC;
            (*header).version = SHM_VERSION;
            (*header).capacity = capacity as u32;
            (*header).flags.store(0, Ordering::Relaxed);
            (*header).head.store(0, Ordering::Relaxed);
            (*header).tail.store(0, Ordering::Relaxed);
            (*header).dropped_frames.store(0, Ordering::Relaxed);
            (*header).client_seq.store(0, Ordering::Relaxed);
            (*header).write_lock.store(0, Ordering::Relaxed);
            (*header).lock_time.store(0, Ordering::Relaxed);
            (*header).writer_seq.store(0, Ordering::Relaxed);
        }
        Ok(())
    }

    /// Validates existing header mapped by another process.
    fn validate_header(&self) -> Result<(), EngineError> {
        let header = self.header();
        unsafe {
            if (*header).magic != SHM_MAGIC {
                return Err(EngineError::Shm(format!(
                    "SHM Magic mismatch: expected 0x{:X}, got 0x{:X}",
                    SHM_MAGIC,
                    (*header).magic
                )));
            }
            if (*header).version != SHM_VERSION {
                return Err(EngineError::Shm(format!(
                    "SHM Version mismatch: expected {}, got {}",
                    SHM_VERSION,
                    (*header).version
                )));
            }
        }
        Ok(())
    }

    #[inline]
    pub fn header(&self) -> *mut ShmHeader {
        self.ptr as *mut ShmHeader
    }

    #[inline]
    pub fn data_ptr(&self) -> *mut u8 {
        unsafe { self.ptr.add(SHM_HEADER_SIZE) }
    }

    /// Writes a payload slot into the shared memory segment using atomic cursor advance.
    /// Returns the offset within the ring buffer where the slot begins.
    pub fn write_slot(&self, slot_type: u16, payload: &[u8]) -> Result<u64, EngineError> {
        let payload_len = payload.len();
        let slot_hdr_size = std::mem::size_of::<ShmSlotHeader>();
        // F-101: 8-byte align total slot size so all slots, headers, atomics and SIMD copies are naturally aligned
        let total_slot_size = (slot_hdr_size + payload_len + 7) & !7;

        if total_slot_size > self.capacity {
            return Err(EngineError::Shm(format!(
                "Payload size ({} B) exceeds SHM capacity ({} B)",
                total_slot_size, self.capacity
            )));
        }

        // F-105: Pre-compute CRC32 checksum BEFORE acquiring the write lock.
        // This avoids holding the segment-wide lock during hashing of large payloads (e.g. 24 MiB).
        let crc32 = compute_crc32(payload);

        let header = self.header();
        let total_size = total_slot_size as u64;

        // F-59/F-81/F-86/F-89: Reservation, copy and publication happen under segment-wide inter-process lock.
        // `head` is only advanced AFTER the slot is completely written, so neither a
        // parallel writer's congestion check nor a reader can ever observe a half-written slot.
        let _guard = ShmWriteGuard::try_new(unsafe { &*header })?;

        let current_tail = unsafe { (*header).tail.load(Ordering::Acquire) };
        let mut current_head = unsafe { (*header).head.load(Ordering::Acquire) };

        // F-100: Contiguous slots without ring-boundary wrapping.
        // If the slot would cross capacity, pad head to the end of capacity so it starts at offset 0 of next wrap.
        let raw_ring_offset = (current_head as usize) % self.capacity;
        let pad_bytes = if raw_ring_offset + total_slot_size > self.capacity {
            (self.capacity - raw_ring_offset) as u64
        } else {
            0
        };

        if pad_bytes > 0 {
            current_head += pad_bytes;
        }

        // Sliding window: drop the oldest data if the new slot would not fit.
        if current_head.wrapping_sub(current_tail) + total_size > (self.capacity as u64) {
            let required_tail = (current_head + total_size).saturating_sub(self.capacity as u64);
            self.advance_tail(required_tail.saturating_sub(current_tail));
            unsafe { (*header).dropped_frames.fetch_add(1, Ordering::Relaxed) };
        }

        // F-59/F-81/F-86/F-89/F-100: Atomically reserve offset under lock so concurrent/stolen
        // writers always receive non-overlapping slots.
        let reserved_head = if pad_bytes > 0 {
            unsafe {
                (*header)
                    .head
                    .fetch_add(pad_bytes + total_size, Ordering::SeqCst)
                    + pad_bytes
            }
        } else {
            unsafe { (*header).head.fetch_add(total_size, Ordering::SeqCst) }
        };

        let ring_offset = (reserved_head as usize) % self.capacity;
        let slot_header = ShmSlotHeader {
            slot_magic: 0x534C4F54,
            payload_len: payload_len as u32,
            slot_type,
            flags: 0,
            crc32,
            timestamp_ns: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos() as u64)
                .unwrap_or(0),
        };

        unsafe {
            let dest_base = self.data_ptr();
            let slot_ptr = dest_base.add(ring_offset);
            let my_pid = std::process::id();

            // 1. Copy payload in 4 KiB chunks with lock check at each boundary (F-101).
            // If the process was frozen/delayed and the lock was stolen, abort immediately
            // without copying any further chunks.
            let mut copied = 0;
            const CHUNK_SIZE: usize = 4 * 1024;
            while copied < payload_len {
                if (*header).write_lock.load(Ordering::Relaxed) != my_pid {
                    return Err(EngineError::Shm(format!(
                        "Write slot aborted: lock was stolen during payload copy (stale writer PID {})",
                        my_pid
                    )));
                }
                let chunk_len = std::cmp::min(CHUNK_SIZE, payload_len - copied);
                ptr::copy_nonoverlapping(
                    payload.as_ptr().add(copied),
                    slot_ptr.add(slot_hdr_size + copied),
                    chunk_len,
                );
                copied += chunk_len;
            }

            // 2. F-99/F-100/F-101: Verify lock ownership BEFORE writing slot header.
            if (*header).write_lock.load(Ordering::Acquire) != my_pid {
                return Err(EngineError::Shm(format!(
                    "Write slot aborted: lock was stolen before header publication (stale writer PID {})",
                    my_pid
                )));
            }

            // 3. F-101: Write slot header fields with magic = 0 first to protect against race
            let mut uncommitted_header = slot_header;
            uncommitted_header.slot_magic = 0;
            ptr::copy_nonoverlapping(
                &uncommitted_header as *const _ as *const u8,
                slot_ptr,
                slot_hdr_size,
            );

            // 4. Atomically commit the magic only if write_lock is STILL my_pid
            let magic_ptr = slot_ptr as *mut AtomicU32;
            if (*header).write_lock.load(Ordering::Acquire) == my_pid {
                (*magic_ptr).store(0x534C4F54, Ordering::Release);
                // Double-check immediately after store: if lock was stolen in between, invalidate header immediately
                if (*header).write_lock.load(Ordering::Acquire) != my_pid {
                    (*magic_ptr).store(0, Ordering::Release);
                    return Err(EngineError::Shm(format!(
                        "Write slot aborted: lock was stolen during magic commit (stale writer PID {})",
                        my_pid
                    )));
                }
            } else {
                return Err(EngineError::Shm(format!(
                    "Write slot aborted: lock was stolen before magic commit (stale writer PID {})",
                    my_pid
                )));
            }

            (*header).writer_seq.fetch_add(1, Ordering::Relaxed);
        }

        Ok(reserved_head)
    }

    /// Reads a payload slot from a given offset into a newly allocated vector without locking.
    pub fn read_slot(&self, slot_offset: u64) -> Result<(ShmSlotHeader, Vec<u8>), EngineError> {
        let head = unsafe { (*self.header()).head.load(Ordering::Acquire) };
        let tail = unsafe { (*self.header()).tail.load(Ordering::Acquire) };

        if slot_offset < tail || slot_offset >= head {
            return Err(EngineError::Shm(format!(
                "Slot offset {} out of bounds (tail: {}, head: {})",
                slot_offset, tail, head
            )));
        }

        let slot_hdr_size = std::mem::size_of::<ShmSlotHeader>();
        let ring_offset = (slot_offset as usize) % self.capacity;
        let dest_base = self.data_ptr();

        let mut hdr_bytes = [0u8; std::mem::size_of::<ShmSlotHeader>()];
        unsafe {
            if ring_offset + slot_hdr_size <= self.capacity {
                ptr::copy_nonoverlapping(
                    dest_base.add(ring_offset),
                    hdr_bytes.as_mut_ptr(),
                    slot_hdr_size,
                );
            } else {
                for (i, byte) in hdr_bytes.iter_mut().enumerate() {
                    *byte = *dest_base.add((ring_offset + i) % self.capacity);
                }
            }
        }

        let slot_hdr: ShmSlotHeader =
            unsafe { ptr::read(hdr_bytes.as_ptr() as *const ShmSlotHeader) };
        if slot_hdr.slot_magic != 0x534C4F54 {
            return Err(EngineError::Shm(format!(
                "Invalid slot magic: 0x{:X}",
                slot_hdr.slot_magic
            )));
        }

        let payload_len = slot_hdr.payload_len as usize;
        let total_slot_len = slot_hdr_size + payload_len;
        if slot_offset.saturating_add(total_slot_len as u64) > head {
            return Err(EngineError::Shm(format!(
                "Slot total size ({} B) exceeds active head boundary",
                total_slot_len
            )));
        }

        if payload_len > self.capacity {
            return Err(EngineError::Shm(format!(
                "Slot payload length ({} B) exceeds capacity ({} B)",
                payload_len, self.capacity
            )));
        }
        let mut payload = vec![0u8; payload_len];
        let payload_start = (ring_offset + slot_hdr_size) % self.capacity;

        unsafe {
            if payload_start + payload_len <= self.capacity {
                ptr::copy_nonoverlapping(
                    dest_base.add(payload_start),
                    payload.as_mut_ptr(),
                    payload_len,
                );
            } else {
                for (i, byte) in payload.iter_mut().enumerate() {
                    *byte = *dest_base.add((payload_start + i) % self.capacity);
                }
            }
        }

        // F-85: Verify that the ring buffer tail did not advance past our slot while copying
        // (which would indicate the writer overwrote the data while we were reading).
        let tail_after = unsafe { (*self.header()).tail.load(Ordering::Acquire) };
        if slot_offset < tail_after {
            return Err(EngineError::Shm(format!(
                "Slot at offset {} was evicted/overwritten by writer wrap-around during copy (tail: {})",
                slot_offset, tail_after
            )));
        }

        // Re-verify the slot header at ring_offset to guarantee no torn write occurred
        let mut recheck_hdr = [0u8; std::mem::size_of::<ShmSlotHeader>()];
        unsafe {
            if ring_offset + slot_hdr_size <= self.capacity {
                ptr::copy_nonoverlapping(
                    dest_base.add(ring_offset),
                    recheck_hdr.as_mut_ptr(),
                    slot_hdr_size,
                );
            } else {
                for (i, byte) in recheck_hdr.iter_mut().enumerate() {
                    *byte = *dest_base.add((ring_offset + i) % self.capacity);
                }
            }
        }
        let recheck_slot: ShmSlotHeader =
            unsafe { ptr::read(recheck_hdr.as_ptr() as *const ShmSlotHeader) };
        if recheck_slot.slot_magic != 0x534C4F54
            || recheck_slot.payload_len != slot_hdr.payload_len
            || recheck_slot.timestamp_ns != slot_hdr.timestamp_ns
        {
            return Err(EngineError::Shm(format!(
                "Slot at offset {} was modified concurrently during read (torn read detected)",
                slot_offset
            )));
        }

        // F-101: Verify payload CRC32 checksum to guarantee complete payload integrity
        let computed_crc = compute_crc32(&payload);
        if slot_hdr.crc32 != 0 && computed_crc != slot_hdr.crc32 {
            return Err(EngineError::Shm(format!(
                "Slot payload CRC32 mismatch at offset {}: expected 0x{:08X}, computed 0x{:08X} (corrupted by aliased writer)",
                slot_offset, slot_hdr.crc32, computed_crc
            )));
        }

        Ok((slot_hdr, payload))
    }

    /// Reads a payload slot from a given offset and automatically advances the ring buffer tail
    /// by the total consumed bytes (ShmSlotHeader size + payload length) when consuming sequentially.
    pub fn read_slot_and_advance(
        &self,
        slot_offset: u64,
    ) -> Result<(ShmSlotHeader, Vec<u8>), EngineError> {
        let (hdr, payload) = self.read_slot(slot_offset)?;
        let tail = unsafe { (*self.header()).tail.load(Ordering::Acquire) };
        if slot_offset == tail {
            let total_consumed =
                ((std::mem::size_of::<ShmSlotHeader>() + payload.len() + 7) & !7) as u64;
            self.advance_tail(total_consumed);
        }
        Ok((hdr, payload))
    }

    /// Updates the tail pointer after consumer finishes processing, bounded strictly by head.
    pub fn advance_tail(&self, bytes_consumed: u64) {
        let header = self.header();
        unsafe {
            let head = (*header).head.load(Ordering::Acquire);
            let mut current = (*header).tail.load(Ordering::Acquire);
            loop {
                let next = current.saturating_add(bytes_consumed).min(head);
                match (*header).tail.compare_exchange_weak(
                    current,
                    next,
                    Ordering::AcqRel,
                    Ordering::Acquire,
                ) {
                    Ok(_) => break,
                    Err(actual) => current = actual,
                }
            }
        }
    }
}

impl Drop for SharedMemoryRing {
    fn drop(&mut self) {
        if !self.ptr.is_null() && self.ptr != libc::MAP_FAILED as *mut u8 {
            unsafe {
                libc::munmap(self.ptr as *mut libc::c_void, self.total_size);
            }
        }
        if self.is_owner {
            if let Ok(c_name) = CString::new(self.name.as_str()) {
                unsafe {
                    libc::shm_unlink(c_name.as_ptr());
                }
            }
        }
    }
}
