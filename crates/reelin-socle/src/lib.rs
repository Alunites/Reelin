//! Cleis desktop application (GPUI). The binary in `main.rs` only parses arguments.

#![forbid(unsafe_code)]

pub mod app;
pub mod assets;
pub mod autofill;
pub mod bill_pdf;
pub mod billing;
pub mod catalogue;
pub mod catalogue_fichiers;
pub mod cloud;
pub mod commandes;
pub mod contact_editor;
pub mod couts;
pub mod demo;
pub mod editor;
pub mod hors_disque;
#[rustfmt::skip]
mod emoji_words;
pub mod folder_org;
pub mod folder_store;
pub mod folders;
pub mod format;
pub mod github_login;
pub mod host;
pub mod i18n;
pub mod instance;
pub mod kit;
pub mod leaks;
pub mod mac_menu;
pub mod mail_check;
pub mod mailbox;
pub mod marquee;
pub mod math;
pub mod nas;
pub mod nav;
pub mod oidc;
pub mod opening;
pub mod org;
pub mod outlook;
pub mod page_pdf;
pub mod pdf_text;
pub mod reelin;
pub mod remote;
pub mod screens;
pub mod scroll;
pub mod sftp;
pub mod sync;
pub mod theme;
pub mod tray;
pub mod ui;
pub mod update;
pub mod webdav;
