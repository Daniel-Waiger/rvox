//! RVox application crate: GUI-free controller (`state`), eframe application
//! (`app`), GPU setup (`gpu`), export jobs (`export`), headless commands
//! (`headless`) and the command line (`cli`).

pub mod app;
pub mod bench;
pub mod cli;
pub mod clipdrag;
pub mod crophandles;
pub mod croplist;
pub mod export;
pub mod gpu;
pub mod headless;
pub mod manual;
pub mod palette;
pub mod imgtools;
pub mod player;
pub mod report;
pub mod sections;
pub mod slicetab;
pub mod state;
pub mod system;
pub mod tools;
pub mod update;
