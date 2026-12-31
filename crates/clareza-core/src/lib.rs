//! Clareza core: what the program can do with the open models, with no
//! interface at all. The window, the terminal, scripts and AI use the same
//! one.
//!
//! Nothing screen-related goes here (egui, wgpu, dialogs). The libraries below
//! this one (IFC, geometry, clash, IDS…) know nothing about sessions or scenes.
//!
//! - [`actions`]: what can be asked for, with the permission level of each
//!   action
//! - [`bench`]: where the actions are performed, with or without a window
//! - [`scene`]: open models, aligned in the same place, and what is visible
//! - [`align`]: fitting one model onto another by axes or points
//! - [`index`], [`table`]: element data, columns and filters
//! - [`rooms`]: spaces and their doors, windows and glazing
//! - [`rules`], [`clearance`], [`naming`]: custom rules
//! - [`verify`]: "Check all", with comparison between runs
//! - [`owners`]: the elements each integrity finding is about
//! - [`revision`]: the changes between two revisions, by kind and as a sheet
//! - [`repair`]: how to fix what the integrity check finds
//! - [`report`]: HTML report of what was checked
//! - [`project`]: a session open without a window
//! - [`model_edits`]: changes to the data of the models, in memory
//! - [`work`]: what a script that is running has already changed
//! - [`typed`]: what someone types for the information of the models
//! - [`classes`]: names of the IFC classes, and what changing one does
//! - [`clashes`]: elements and test matrix from the scene
//! - [`issues`]: issues and BCF
//! - [`draft`]: new issues, by hand or from the results of the checks
//! - [`session`]: `.clz` file
//! - [`saved`]: the session file the project came from and goes back to
//! - [`tools`]: the tools offered to AIs, scripts and extensions
//! - [`extensions`]: the extensions folder and their buttons
//! - [`help`]: the page of the documentation about each part
//! - [`duplicates`]: which of two equal elements stays, and what the other loses
//! - [`taken`]: elements that an edit took out, and that undoing brings back
//! - [`undo`]: undo and redo for the whole project
//! - [`coordinates`]: where each model says it is
//! - [`position`]: the position adjustment written in the IFC
//! - [`measure`]: distances and elevations
//! - [`camera`], [`section`], [`colorize`]: view, section and colors saved with
//!   the session and with issues

pub mod actions;
pub mod added;
pub mod align;
pub mod bench;
pub mod camera;
pub mod chosen;
pub mod clashes;
pub mod classes;
pub mod clean;
pub mod clearance;
pub mod colorize;
pub mod coordinates;
pub mod disk;
pub mod draft;
pub mod dress;
pub mod duplicates;
pub mod extensions;
mod headless;
pub mod help;
pub mod index;
pub mod issues;
pub mod locate;
pub mod measure;
pub mod model_edits;
pub mod naming;
pub mod owners;
pub mod position;
pub mod project;
pub mod repair;
pub mod report;
pub mod result_colors;
pub mod revision;
pub mod rooms;
pub mod rules;
pub mod saved;
pub mod scene;
pub mod section;
pub mod session;
pub mod sha256;
pub mod sheets;
pub mod table;
pub mod taken;
pub mod tools;
pub mod typed;
pub mod undo;
pub mod verify;
pub mod work;
