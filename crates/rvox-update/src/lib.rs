//! # rvox-update - software updates from inside the program
//!
//! RVox is a folder that is unpacked anywhere; nothing is installed. This crate does
//! everything of an update except the dialog:
//!
//! ```no_run
//! use rvox_core::{CancelToken, Progress};
//! use rvox_update::{HttpsTransport, Program, Version, check};
//!
//! let running = Version::parse("0.1.1").unwrap();
//! let program = Program::locate(running)?;
//! let transport = HttpsTransport::new("0.1.1");
//! if let Some(offer) = check(&transport, running, None, &CancelToken::new())?.offer {
//!     // show offer.notes, then:
//!     program.install(&transport, &offer, true, &Progress::default(), &|_| {}, &CancelToken::new())?;
//!     // start program.layout.exe() when the user chooses "Restart now".
//! }
//! // Back to the version before:
//! program.revert()?;
//! # Ok::<(), rvox_core::Error>(())
//! ```
//!
//! ## Folder layout
//! `rvox.exe`, `manual/` and the notes are the current version; `versions/previous` holds
//! the version before, `versions/staging` is the download area and `versions/state.json`
//! records which version is where. An update renames the files of the current version into
//! `versions/previous` and the new files into their place; nothing is overwritten and the
//! running program file is only renamed. When a rename fails, the renames before it are
//! undone. Files in the folder that belong to no version are not touched.
//!
//! ## What is trusted
//! The program is not code-signed. A download is accepted when its size and SHA-256 are
//! those that the list of releases gives, and the list comes over HTTPS from
//! `api.github.com`. Downloaded files are never run by this crate.

mod changes;
mod download;
mod feed;
mod layout;
mod lock;
mod names;
mod policy;
mod program;
mod swap;
mod transport;
mod unpack;
mod version;

/// The name of the program file.
pub const EXE_NAME: &str = "rvox.exe";

pub use changes::{Changes, Item, MAX_LINE, MAX_LINES, MAX_TITLE, VersionNotes, items_from_release_text};
pub use download::{DOWNLOAD_NAME, download, sha256_of_file};
pub use feed::{Asset, CHANGES_ASSET, DOWNLOAD_PAGE, MAX_JSON_BYTES, MAX_ZIP_BYTES, Offer, PLATFORM, RELEASES_URL, Release, asset_name, find_update, offer_notes, package_name, parse_releases};
pub use layout::{Installed, Layout, SHIPPED, State};
pub use lock::UpdateLock;
pub use policy::{Blocked, CHECK_EVERY_SECONDS, Facts, NO_UPDATE_ENV, NO_UPDATES_FILE, auto_check_due, blocked_change, blocked_install};
pub use program::{Checked, Outcome, Program, Stage, Status, check};
pub use swap::Swapped;
pub use transport::{ALLOWED_HOSTS, CONNECT_TIMEOUT, FileTransport, HttpsTransport, LIST_TIMEOUT, Transport};
pub use unpack::{LIMITS, Limits, unpack};
pub use version::Version;
