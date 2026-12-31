//! The dialog of the system that chooses files. In the tests nobody answers it,
//! so the test says beforehand what was chosen.

#[cfg(not(test))]
pub use rfd::FileDialog;

#[cfg(test)]
pub use answered::{FileDialog, will_choose};

#[cfg(test)]
mod answered {
    use std::cell::RefCell;
    use std::collections::VecDeque;
    use std::path::{Path, PathBuf};

    thread_local! {
        static ANSWERS: RefCell<VecDeque<Option<PathBuf>>> = const { RefCell::new(VecDeque::new()) };
    }

    /// The answer to the next dialog that opens. `None`: canceled.
    pub fn will_choose(path: Option<PathBuf>) {
        ANSWERS.with_borrow_mut(|a| a.push_back(path));
    }

    /// The methods of `rfd::FileDialog` that the program uses.
    pub struct FileDialog;

    impl FileDialog {
        pub fn new() -> Self {
            Self
        }

        pub fn set_directory(self, _: impl AsRef<Path>) -> Self {
            self
        }

        pub fn set_title(self, _: impl Into<String>) -> Self {
            self
        }

        pub fn set_file_name(self, _: impl Into<String>) -> Self {
            self
        }

        pub fn add_filter(self, _: impl Into<String>, _: &[impl ToString]) -> Self {
            self
        }

        pub fn save_file(self) -> Option<PathBuf> {
            let next = ANSWERS.with_borrow_mut(VecDeque::pop_front);
            next.expect("a file dialog opened without the test expecting it")
        }

        pub fn pick_file(self) -> Option<PathBuf> {
            self.save_file()
        }

        pub fn pick_folder(self) -> Option<PathBuf> {
            self.save_file()
        }

        pub fn pick_files(self) -> Option<Vec<PathBuf>> {
            self.save_file().map(|f| vec![f])
        }
    }
}
