//! Platform socket/process inspection backends behind [`crate::os_llm::SocketInspector`].

pub(crate) mod parse;
#[cfg(unix)]
pub mod unix;
#[cfg(windows)]
pub mod windows;
