use std::io::{self, Read, Write};

use windows::Win32::Foundation::{
    CloseHandle, ERROR_PIPE_CONNECTED, GetLastError, HANDLE, INVALID_HANDLE_VALUE,
};
use windows::Win32::Storage::FileSystem::{
    FlushFileBuffers, PIPE_ACCESS_DUPLEX, ReadFile, WriteFile,
};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE,
    PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT,
};
use windows::core::PCWSTR;

pub struct PipeServer {
    handle: HANDLE,
}

impl PipeServer {
    pub fn create_and_wait(name: &str) -> io::Result<Self> {
        let mut wide: Vec<u16> = name.encode_utf16().collect();
        wide.push(0);

        let handle = unsafe {
            CreateNamedPipeW(
                PCWSTR(wide.as_ptr()),
                PIPE_ACCESS_DUPLEX,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                1,
                64 * 1024,
                64 * 1024,
                0,
                None,
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }

        let server = Self { handle };
        let connected = unsafe { ConnectNamedPipe(server.handle, None) };
        if connected.is_err() {
            let code = unsafe { GetLastError() };
            if code != ERROR_PIPE_CONNECTED {
                return Err(io::Error::from_raw_os_error(code.0 as i32));
            }
        }
        Ok(server)
    }
}

impl Read for PipeServer {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        let mut bytes_read = 0u32;
        let result = unsafe { ReadFile(self.handle, Some(buf), Some(&mut bytes_read), None) };
        if let Err(e) = result {
            return Err(io::Error::new(io::ErrorKind::BrokenPipe, e.to_string()));
        }
        Ok(bytes_read as usize)
    }
}

impl Write for PipeServer {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        let mut bytes_written = 0u32;
        let result = unsafe { WriteFile(self.handle, Some(buf), Some(&mut bytes_written), None) };
        if let Err(e) = result {
            return Err(io::Error::new(io::ErrorKind::BrokenPipe, e.to_string()));
        }
        Ok(bytes_written as usize)
    }

    fn flush(&mut self) -> io::Result<()> {
        let _ = unsafe { FlushFileBuffers(self.handle) };
        Ok(())
    }
}

impl Drop for PipeServer {
    fn drop(&mut self) {
        unsafe {
            let _ = FlushFileBuffers(self.handle);
            let _ = DisconnectNamedPipe(self.handle);
            let _ = CloseHandle(self.handle);
        }
    }
}
