//! Works with small servers of our own on this PC. Nothing here reaches another computer.

#![allow(clippy::unwrap_used, clippy::panic)]

mod cases;
mod dav;
#[path = "../../../../tests/shared/free_folder.rs"]
mod free_folder;
mod ftp;
mod ftp_server;
mod http_server;
mod s3;
mod s3_server;
mod shared;
mod ssh;
mod ssh_server;
mod support;
mod trust;
