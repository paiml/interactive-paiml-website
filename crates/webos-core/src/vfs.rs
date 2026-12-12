//! Deterministic BTreeMap VFS with inode accounting, PageCache, and simulated ZRAM compression slab.

use std::collections::BTreeMap;

/// Maximum total file bytes stored across the entire VFS (`4 MiB`).
pub const MAX_VFS_BYTES: usize = 4 * 1024 * 1024;
/// Maximum total inode entries in the VFS (`512`).
pub const MAX_INODES: usize = 512;

/// VFS inode entry kind.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InodeKind {
    Dir,
    File(Vec<u8>),
}

/// Deterministic VFS inode metadata + data.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Inode {
    pub id: u32,
    pub path: String,
    pub kind: InodeKind,
}

/// VFS error codes matching POSIX `ENOSPC` / `ENOENT` / `EISDIR` / `ENOTDIR`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VfsError {
    NoSpace,
    NotFound,
    IsDir,
    NotDir,
}

/// Page cache hit/miss accounting.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PageCache {
    pub cached_bytes: BTreeMap<String, usize>,
    pub hits: u64,
    pub misses: u64,
}

impl PageCache {
    pub fn record_read(&mut self, path: &str, size: usize) {
        if self.cached_bytes.get(path) == Some(&size) {
            self.hits += 1;
        } else {
            self.misses += 1;
            self.cached_bytes.insert(path.to_string(), size);
        }
    }

    #[must_use]
    pub fn hit_ratio(&self) -> f64 {
        let total = self.hits + self.misses;
        if total == 0 {
            0.0
        } else {
            self.hits as f64 / total as f64
        }
    }
}

/// Simulated ZRAM hydraulic compression slab (same-fill fast path + RLE estimate).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ZramSlab {
    pub raw_bytes: usize,
    pub compressed_bytes: usize,
    pub same_fill_pages: u64,
}

impl ZramSlab {
    pub fn ingest_page(&mut self, data: &[u8]) {
        if data.is_empty() {
            return;
        }
        self.raw_bytes = self.raw_bytes.saturating_add(data.len());
        let first = data[0];
        if data.iter().all(|&b| b == first) {
            self.same_fill_pages += 1;
            self.compressed_bytes = self.compressed_bytes.saturating_add(8);
        } else {
            // Deterministic compression estimate based on adjacent byte transitions
            let mut transitions = 1usize;
            for w in data.windows(2) {
                if w[0] != w[1] {
                    transitions += 1;
                }
            }
            let est = (transitions * 2).min(data.len()).max(16);
            self.compressed_bytes = self.compressed_bytes.saturating_add(est);
        }
    }

    #[must_use]
    pub fn compression_ratio(&self) -> f64 {
        if self.compressed_bytes == 0 {
            1.0
        } else {
            self.raw_bytes as f64 / self.compressed_bytes as f64
        }
    }
}

/// Deterministic in-memory VFS backed solely by `BTreeMap`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Vfs {
    pub path_to_inode: BTreeMap<String, u32>,
    pub inodes: BTreeMap<u32, Inode>,
    pub next_inode: u32,
    pub used_bytes: usize,
    pub max_bytes: usize,
    pub max_inodes: usize,
}

impl Default for Vfs {
    fn default() -> Self {
        Self::new_seeded()
    }
}

impl Vfs {
    #[must_use]
    pub fn new_seeded() -> Self {
        let mut vfs = Self {
            path_to_inode: BTreeMap::new(),
            inodes: BTreeMap::new(),
            next_inode: 1,
            used_bytes: 0,
            max_bytes: MAX_VFS_BYTES,
            max_inodes: MAX_INODES,
        };
        let _ = vfs.mkdir_all("/");
        let _ = vfs.mkdir_all("/home/user");
        let _ = vfs.mkdir_all("/tmp");
        let _ = vfs.mkdir_all("/var/log");
        let access_log = concat!(
            "10.0.1.11 GET /api/infer 200 12ms\n",
            "10.0.1.12 POST /api/infer 500 842ms oom\n",
            "10.0.1.13 GET /healthz 200 1ms\n",
            "10.0.1.14 POST /api/train 500 910ms timeout\n",
            "10.0.1.15 GET /metrics 200 3ms\n",
            "10.0.1.16 POST /api/infer 500 790ms reset\n",
            "10.0.1.17 GET /api/status 200 4ms\n",
        );
        let _ = vfs.write_file("/var/log/access.log", access_log.as_bytes(), false);
        let _ = vfs.write_file(
            "/home/user/README.txt",
            b"Glass Kernel v1: try `cat /var/log/access.log | grep 500 | wc -l`\n",
            false,
        );
        vfs
    }

    /// Normalize a relative or absolute POSIX path against `cwd`.
    #[must_use]
    pub fn resolve_path(cwd: &str, raw: &str) -> String {
        let joined = join_path(cwd, raw);
        let mut parts: Vec<&str> = Vec::new();
        for seg in joined.split('/') {
            match seg {
                "" | "." => {}
                ".." => {
                    parts.pop();
                }
                name => parts.push(name),
            }
        }
        format!("/{}", parts.join("/"))
    }

    pub fn mkdir_all(&mut self, abs_path: &str) -> Result<(), VfsError> {
        let norm = Self::resolve_path("/", abs_path);
        if !self.path_to_inode.contains_key("/") {
            self.alloc_inode("/", InodeKind::Dir)?;
        }
        if norm == "/" {
            return Ok(());
        }
        let mut acc = String::new();
        for seg in norm.trim_start_matches('/').split('/') {
            acc.push('/');
            acc.push_str(seg);
            if let Some(&id) = self.path_to_inode.get(&acc) {
                if !matches!(self.inodes[&id].kind, InodeKind::Dir) {
                    return Err(VfsError::NotDir);
                }
            } else {
                self.alloc_inode(&acc, InodeKind::Dir)?;
            }
        }
        Ok(())
    }

    /// Check byte/inode quota BEFORE allocating file content.
    pub fn check_write_budget(
        &self,
        abs_path: &str,
        add_len: usize,
        append: bool,
    ) -> Result<(), VfsError> {
        match self.path_to_inode.get(abs_path) {
            Some(&id) => self.overwrite_total(id, add_len, append).map(|_| ()),
            None => self.check_new_file_budget(add_len),
        }
    }

    /// Quota check for a path that has no inode yet.
    fn check_new_file_budget(&self, add_len: usize) -> Result<(), VfsError> {
        if self.inodes.len() >= self.max_inodes {
            return Err(VfsError::NoSpace);
        }
        if self.used_bytes.saturating_add(add_len) > self.max_bytes {
            return Err(VfsError::NoSpace);
        }
        Ok(())
    }

    /// Bytes in use after writing `add_len` bytes to an existing file.
    fn overwrite_total(&self, id: u32, add_len: usize, append: bool) -> Result<usize, VfsError> {
        let InodeKind::File(existing) = &self.inodes[&id].kind else {
            return Err(VfsError::IsDir);
        };
        let freed = if append { 0 } else { existing.len() };
        total_after_write(self.used_bytes, freed, add_len, self.max_bytes)
    }

    pub fn write_file(
        &mut self,
        abs_path: &str,
        data: &[u8],
        append: bool,
    ) -> Result<(), VfsError> {
        let norm = Self::resolve_path("/", abs_path);
        if let Some(parent) = parent_dir(&norm) {
            self.mkdir_all(parent)?;
        }
        if let Some(&id) = self.path_to_inode.get(&norm) {
            return self.overwrite_file(id, data, append);
        }
        self.check_write_budget(&norm, data.len(), append)?;
        self.alloc_inode(&norm, InodeKind::File(data.to_vec()))?;
        self.used_bytes += data.len();
        Ok(())
    }

    /// Append to, or replace, the content of an existing file.
    fn overwrite_file(&mut self, id: u32, data: &[u8], append: bool) -> Result<(), VfsError> {
        let inode = self.inodes.get_mut(&id).expect("inode");
        let InodeKind::File(buf) = &mut inode.kind else {
            return Err(VfsError::IsDir);
        };
        let freed = if append { 0 } else { buf.len() };
        self.used_bytes = total_after_write(self.used_bytes, freed, data.len(), self.max_bytes)?;
        if !append {
            buf.clear();
        }
        buf.extend_from_slice(data);
        Ok(())
    }

    pub fn read_file(&self, abs_path: &str) -> Result<&[u8], VfsError> {
        let norm = Self::resolve_path("/", abs_path);
        let id = self.path_to_inode.get(&norm).ok_or(VfsError::NotFound)?;
        match &self.inodes[id].kind {
            InodeKind::Dir => Err(VfsError::IsDir),
            InodeKind::File(data) => Ok(data.as_slice()),
        }
    }

    pub fn is_dir(&self, abs_path: &str) -> bool {
        let norm = Self::resolve_path("/", abs_path);
        self.path_to_inode
            .get(&norm)
            .is_some_and(|id| matches!(self.inodes[id].kind, InodeKind::Dir))
    }

    pub fn list_dir(&self, abs_path: &str) -> Result<Vec<String>, VfsError> {
        let norm = Self::resolve_path("/", abs_path);
        let id = self.path_to_inode.get(&norm).ok_or(VfsError::NotFound)?;
        if !matches!(self.inodes[id].kind, InodeKind::Dir) {
            return Err(VfsError::NotDir);
        }
        let prefix = if norm == "/" {
            "/".to_string()
        } else {
            format!("{norm}/")
        };
        let mut entries = Vec::new();
        for p in self.path_to_inode.keys() {
            if let Some(rest) = p.strip_prefix(&prefix) {
                if !rest.is_empty() && !rest.contains('/') {
                    entries.push(rest.to_string());
                }
            }
        }
        Ok(entries)
    }

    pub fn remove(&mut self, abs_path: &str) -> Result<(), VfsError> {
        let norm = Self::resolve_path("/", abs_path);
        if norm == "/" {
            return Err(VfsError::IsDir);
        }
        let id = self.path_to_inode.remove(&norm).ok_or(VfsError::NotFound)?;
        let inode = self.inodes.remove(&id).expect("inode");
        if let InodeKind::File(data) = inode.kind {
            self.used_bytes = self.used_bytes.saturating_sub(data.len());
        }
        Ok(())
    }

    fn alloc_inode(&mut self, norm_path: &str, kind: InodeKind) -> Result<u32, VfsError> {
        if self.inodes.len() >= self.max_inodes {
            return Err(VfsError::NoSpace);
        }
        let id = self.next_inode;
        self.next_inode += 1;
        self.path_to_inode.insert(norm_path.to_string(), id);
        self.inodes.insert(
            id,
            Inode {
                id,
                path: norm_path.to_string(),
                kind,
            },
        );
        Ok(id)
    }
}

/// Bytes in use after freeing `freed` and adding `add_len`, if the quota allows it.
fn total_after_write(
    used: usize,
    freed: usize,
    add_len: usize,
    max: usize,
) -> Result<usize, VfsError> {
    let total = used.saturating_sub(freed).saturating_add(add_len);
    if total > max {
        return Err(VfsError::NoSpace);
    }
    Ok(total)
}

/// Absolute, not yet normalised, form of `raw` as seen from `cwd`.
fn join_path(cwd: &str, raw: &str) -> String {
    if raw.starts_with('/') {
        raw.to_string()
    } else {
        format!("{cwd}/{raw}")
    }
}

fn parent_dir(norm: &str) -> Option<&str> {
    if norm == "/" {
        return None;
    }
    let idx = norm.rfind('/')?;
    Some(if idx == 0 { "/" } else { &norm[..idx] })
}

#[cfg(test)]
mod pin_579_vfs_write_accounting {
    use super::*;

    #[test]
    fn append_and_replace_adjust_used_bytes_by_delta() {
        let mut vfs = Vfs::new_seeded();
        let base = vfs.used_bytes;
        assert_eq!(vfs.write_file("/tmp/a", b"abc", false), Ok(()));
        assert_eq!(vfs.used_bytes, base + 3);
        assert_eq!(vfs.write_file("/tmp/a", b"xy", true), Ok(()));
        assert_eq!(vfs.used_bytes, base + 5);
        assert_eq!(vfs.read_file("/tmp/a"), Ok(&b"abcxy"[..]));
        assert_eq!(vfs.write_file("/tmp/a", b"z", false), Ok(()));
        assert_eq!(vfs.used_bytes, base + 1);
        assert_eq!(vfs.read_file("/tmp/a"), Ok(&b"z"[..]));
    }

    #[test]
    fn quota_boundary_refuses_without_partial_write() {
        let mut vfs = Vfs::new_seeded();
        let base = vfs.used_bytes;
        vfs.max_bytes = base + 4;
        assert_eq!(vfs.write_file("/tmp/b", b"abcd", false), Ok(()));
        assert_eq!(
            vfs.write_file("/tmp/c", b"e", false),
            Err(VfsError::NoSpace)
        );
        assert_eq!(vfs.read_file("/tmp/c"), Err(VfsError::NotFound));
        assert_eq!(vfs.write_file("/tmp/b", b"f", true), Err(VfsError::NoSpace));
        assert_eq!(vfs.read_file("/tmp/b"), Ok(&b"abcd"[..]));
        assert_eq!(vfs.write_file("/tmp/b", b"xy", false), Ok(()));
        assert_eq!(vfs.used_bytes, base + 2);
        vfs.max_inodes = vfs.inodes.len();
        assert_eq!(vfs.write_file("/tmp/z", b"", false), Err(VfsError::NoSpace));
    }
}

#[cfg(test)]
mod vfs_page_cache_list_remove_pins_578 {
    use super::*;

    #[test]
    fn page_cache_counts_hits_and_size_change_misses() {
        let mut cache = PageCache::default();
        assert!(cache.hit_ratio().abs() < 1e-12);
        cache.record_read("/a", 10);
        assert_eq!((cache.hits, cache.misses), (0, 1));
        cache.record_read("/a", 10);
        assert_eq!((cache.hits, cache.misses), (1, 1));
        cache.record_read("/a", 11);
        assert_eq!((cache.hits, cache.misses), (1, 2));
        assert_eq!(cache.cached_bytes.get("/a"), Some(&11));
        assert!((cache.hit_ratio() - 1.0 / 3.0).abs() < 1e-12);
    }

    #[test]
    fn remove_reports_dir_and_missing_and_frees_bytes() {
        let mut vfs = Vfs::new_seeded();
        assert_eq!(vfs.write_file("/tmp/a", b"1", false), Ok(()));
        let before = vfs.used_bytes;
        assert_eq!(vfs.remove("/"), Err(VfsError::IsDir));
        assert_eq!(vfs.remove("/tmp/zz"), Err(VfsError::NotFound));
        assert_eq!(vfs.remove("/tmp/a"), Ok(()));
        assert_eq!(vfs.used_bytes, before - 1);
    }

    #[test]
    fn mkdir_all_through_file_and_read_dir_errors() {
        let mut vfs = Vfs::new_seeded();
        assert_eq!(vfs.write_file("/tmp/f", b"x", false), Ok(()));
        assert_eq!(vfs.mkdir_all("/tmp/f/g"), Err(VfsError::NotDir));
        assert_eq!(vfs.read_file("/tmp"), Err(VfsError::IsDir));
        assert!(vfs.is_dir("/tmp"));
        assert!(!vfs.is_dir("/tmp/f"));
        assert!(!vfs.is_dir("/missing"));
        assert_eq!(vfs.mkdir_all("/"), Ok(()));
    }
}

#[cfg(test)]
mod pin_599_vfs_resolve_and_zram_same_fill {
    use super::*;

    #[test]
    fn resolve_path_pops_dotdot_and_drops_empty_relative() {
        assert_eq!(
            Vfs::resolve_path("/home/user", "../tmp/./x//y"),
            "/home/tmp/x/y"
        );
        assert_eq!(Vfs::resolve_path("/home/user", ""), "/home/user");
    }

    #[test]
    fn same_fill_page_costs_eight_bytes_and_empty_page_is_noop() {
        let mut slab = ZramSlab::default();
        slab.ingest_page(&[0u8; 4096]);
        assert_eq!(slab.raw_bytes, 4096);
        assert_eq!(slab.compressed_bytes, 8);
        assert_eq!(slab.same_fill_pages, 1);
        assert!((slab.compression_ratio() - 512.0).abs() < 1e-12);
        let mut empty = ZramSlab::default();
        empty.ingest_page(&[]);
        assert_eq!(empty, ZramSlab::default());
        assert!((empty.compression_ratio() - 1.0).abs() < 1e-12);
    }
}
