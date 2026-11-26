use std::collections::HashMap;
use std::fs::{Metadata, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Component, Path, PathBuf};
use std::time::UNIX_EPOCH;

use russh_sftp::protocol::{
    Attrs, Data, File, FileAttributes, Handle, Name, OpenFlags, SftpHandle, Status, StatusCode,
    Version,
};
use tracing::debug;

enum OpenEntry {
    File(std::fs::File),
    Dir {
        entries: Vec<File>,
        done: bool,
    },
}

pub struct LocalSftpHandler {
    home_dir: PathBuf,
    next_handle: u64,
    handles: HashMap<SftpHandle, OpenEntry>,
}

impl LocalSftpHandler {
    pub fn new() -> Self {
        Self {
            home_dir: crate::exec::default_working_dir(),
            next_handle: 1,
            handles: HashMap::new(),
        }
    }

    fn alloc_handle(&mut self) -> SftpHandle {
        let id = self.next_handle;
        self.next_handle += 1;
        SftpHandle::from(format!("h-{id}"))
    }

    fn resolve_path(&self, raw: &str) -> PathBuf {
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed == "." || trimmed == "~" {
            return self.home_dir.clone();
        }
        if let Some(rest) = trimmed.strip_prefix("~/") {
            return normalize_lexical(&self.home_dir.join(rest));
        }

        // On Windows, OpenSSH sftp/scp may send `/C:/Users/...`
        #[cfg(windows)]
        {
            let bytes = trimmed.as_bytes();
            if bytes.len() >= 3 && bytes[0] == b'/' && bytes[2] == b':' {
                return normalize_lexical(Path::new(&trimmed[1..]));
            }
        }

        let p = Path::new(trimmed);
        if p.is_absolute() {
            normalize_lexical(p)
        } else {
            normalize_lexical(&self.home_dir.join(p))
        }
    }

    fn to_sftp_path(path: &Path) -> String {
        let s = path.to_string_lossy();
        #[cfg(windows)]
        {
            let clean = s.strip_prefix(r"\\?\").unwrap_or(&s);
            let slashed = clean.replace('\\', "/");
            if !slashed.starts_with('/') {
                format!("/{slashed}")
            } else {
                slashed
            }
        }
        #[cfg(not(windows))]
        {
            s.into_owned()
        }
    }

    fn ok_status(id: u32) -> Status {
        Status {
            id,
            status_code: StatusCode::Ok,
            error_message: "Ok".to_string(),
            language_tag: "en-US".to_string(),
        }
    }
}

fn normalize_lexical(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

fn map_io_err(err: std::io::Error) -> StatusCode {
    match err.kind() {
        std::io::ErrorKind::NotFound => StatusCode::NoSuchFile,
        std::io::ErrorKind::PermissionDenied => StatusCode::PermissionDenied,
        _ => StatusCode::Failure,
    }
}

fn metadata_to_attrs(meta: &Metadata) -> FileAttributes {
    let mut attrs = FileAttributes::default();
    attrs.size = Some(meta.len());

    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        attrs.uid = Some(meta.uid());
        attrs.gid = Some(meta.gid());
        attrs.permissions = Some(meta.mode());
    }

    #[cfg(not(unix))]
    {
        let mode = if meta.is_dir() {
            0o040755
        } else if meta.permissions().readonly() {
            0o100444
        } else {
            0o100644
        };
        attrs.permissions = Some(mode);
    }

    if let Ok(mtime) = meta.modified()
        && let Ok(dur) = mtime.duration_since(UNIX_EPOCH)
    {
        attrs.mtime = Some(dur.as_secs() as u32);
    }
    if let Ok(atime) = meta.accessed()
        && let Ok(dur) = atime.duration_since(UNIX_EPOCH)
    {
        attrs.atime = Some(dur.as_secs() as u32);
    }

    attrs
}

impl russh_sftp::server::Handler for LocalSftpHandler {
    type Error = StatusCode;

    fn unimplemented(&self) -> Self::Error {
        StatusCode::OpUnsupported
    }

    async fn init(
        &mut self,
        version: u32,
        _extensions: HashMap<String, String>,
    ) -> Result<Version, Self::Error> {
        debug!("SFTP init client version={version}");
        Ok(Version::new())
    }

    async fn realpath(&mut self, id: u32, path: String) -> Result<Name, Self::Error> {
        let resolved = self.resolve_path(&path);
        let canonical = std::fs::canonicalize(&resolved).unwrap_or(resolved);
        let sftp_path = Self::to_sftp_path(&canonical);
        debug!("SFTP realpath '{path}' -> '{sftp_path}'");
        Ok(Name {
            id,
            files: vec![File::dummy(sftp_path)],
        })
    }

    async fn stat(&mut self, id: u32, path: String) -> Result<Attrs, Self::Error> {
        let p = self.resolve_path(&path);
        let meta = std::fs::metadata(&p).map_err(map_io_err)?;
        Ok(Attrs {
            id,
            attrs: metadata_to_attrs(&meta),
        })
    }

    async fn lstat(&mut self, id: u32, path: String) -> Result<Attrs, Self::Error> {
        let p = self.resolve_path(&path);
        let meta = std::fs::symlink_metadata(&p).map_err(map_io_err)?;
        Ok(Attrs {
            id,
            attrs: metadata_to_attrs(&meta),
        })
    }

    async fn fstat(&mut self, id: u32, handle: SftpHandle) -> Result<Attrs, Self::Error> {
        match self.handles.get(&handle) {
            Some(OpenEntry::File(f)) => {
                let meta = f.metadata().map_err(map_io_err)?;
                Ok(Attrs {
                    id,
                    attrs: metadata_to_attrs(&meta),
                })
            }
            _ => Err(StatusCode::NoSuchFile),
        }
    }

    async fn setstat(
        &mut self,
        id: u32,
        _path: String,
        _attrs: FileAttributes,
    ) -> Result<Status, Self::Error> {
        Ok(Self::ok_status(id))
    }

    async fn fsetstat(
        &mut self,
        id: u32,
        _handle: SftpHandle,
        _attrs: FileAttributes,
    ) -> Result<Status, Self::Error> {
        Ok(Self::ok_status(id))
    }

    async fn opendir(&mut self, id: u32, path: String) -> Result<Handle, Self::Error> {
        let p = self.resolve_path(&path);
        let rd = std::fs::read_dir(&p).map_err(map_io_err)?;
        let mut entries = Vec::new();
        for item in rd.flatten() {
            let name = item.file_name().to_string_lossy().into_owned();
            let attrs = item
                .metadata()
                .map(|m| metadata_to_attrs(&m))
                .unwrap_or_default();
            entries.push(File::new(name, attrs));
        }
        let handle = self.alloc_handle();
        self.handles.insert(
            handle.clone(),
            OpenEntry::Dir {
                entries,
                done: false,
            },
        );
        Ok(Handle { id, handle })
    }

    async fn readdir(&mut self, id: u32, handle: SftpHandle) -> Result<Name, Self::Error> {
        match self.handles.get_mut(&handle) {
            Some(OpenEntry::Dir { entries, done }) => {
                if *done {
                    return Err(StatusCode::Eof);
                }
                *done = true;
                Ok(Name {
                    id,
                    files: std::mem::take(entries),
                })
            }
            _ => Err(StatusCode::Failure),
        }
    }

    async fn open(
        &mut self,
        id: u32,
        filename: String,
        pflags: OpenFlags,
        _attrs: FileAttributes,
    ) -> Result<Handle, Self::Error> {
        let p = self.resolve_path(&filename);
        let mut opts = OpenOptions::new();
        if pflags.contains(OpenFlags::READ) {
            opts.read(true);
        }
        if pflags.contains(OpenFlags::WRITE) {
            opts.write(true);
        }
        if pflags.contains(OpenFlags::APPEND) {
            opts.append(true);
        }
        if pflags.contains(OpenFlags::CREATE) {
            opts.create(true);
        }
        if pflags.contains(OpenFlags::TRUNCATE) {
            opts.truncate(true);
        }
        if pflags.contains(OpenFlags::EXCLUDE) {
            opts.create_new(true);
        }
        if !pflags.contains(OpenFlags::READ)
            && !pflags.contains(OpenFlags::WRITE)
            && !pflags.contains(OpenFlags::APPEND)
        {
            opts.read(true);
        }

        let file = opts.open(&p).map_err(map_io_err)?;
        let handle = self.alloc_handle();
        self.handles.insert(handle.clone(), OpenEntry::File(file));
        Ok(Handle { id, handle })
    }

    async fn read(
        &mut self,
        id: u32,
        handle: SftpHandle,
        offset: u64,
        len: u32,
    ) -> Result<Data, Self::Error> {
        let file = match self.handles.get_mut(&handle) {
            Some(OpenEntry::File(f)) => f,
            _ => return Err(StatusCode::Failure),
        };
        file.seek(SeekFrom::Start(offset)).map_err(map_io_err)?;
        let capped = (len as usize).min(65536);
        let mut buf = vec![0u8; capped];
        let n = file.read(&mut buf).map_err(map_io_err)?;
        if n == 0 {
            return Err(StatusCode::Eof);
        }
        buf.truncate(n);
        Ok(Data { id, data: buf })
    }

    async fn write(
        &mut self,
        id: u32,
        handle: SftpHandle,
        offset: u64,
        data: Vec<u8>,
    ) -> Result<Status, Self::Error> {
        let file = match self.handles.get_mut(&handle) {
            Some(OpenEntry::File(f)) => f,
            _ => return Err(StatusCode::Failure),
        };
        file.seek(SeekFrom::Start(offset)).map_err(map_io_err)?;
        file.write_all(&data).map_err(map_io_err)?;
        Ok(Self::ok_status(id))
    }

    async fn close(&mut self, id: u32, handle: SftpHandle) -> Result<Status, Self::Error> {
        self.handles.remove(&handle);
        Ok(Self::ok_status(id))
    }

    async fn remove(&mut self, id: u32, filename: String) -> Result<Status, Self::Error> {
        let p = self.resolve_path(&filename);
        std::fs::remove_file(&p).map_err(map_io_err)?;
        Ok(Self::ok_status(id))
    }

    async fn rename(
        &mut self,
        id: u32,
        oldpath: String,
        newpath: String,
    ) -> Result<Status, Self::Error> {
        let old_p = self.resolve_path(&oldpath);
        let new_p = self.resolve_path(&newpath);
        std::fs::rename(&old_p, &new_p).map_err(map_io_err)?;
        Ok(Self::ok_status(id))
    }

    async fn mkdir(
        &mut self,
        id: u32,
        path: String,
        _attrs: FileAttributes,
    ) -> Result<Status, Self::Error> {
        let p = self.resolve_path(&path);
        std::fs::create_dir(&p).map_err(map_io_err)?;
        Ok(Self::ok_status(id))
    }

    async fn rmdir(&mut self, id: u32, path: String) -> Result<Status, Self::Error> {
        let p = self.resolve_path(&path);
        std::fs::remove_dir(&p).map_err(map_io_err)?;
        Ok(Self::ok_status(id))
    }
}
