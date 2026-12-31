# Name and images

The name in `name.txt` and the images in this folder identify Clareza. They are not covered by the GNU General Public License: their use is governed by [TRADEMARKS.md](../../TRADEMARKS.md).

A modified version replaces them here, keeping the file names and the proportions of the images. The programs, the installer, the applications menu and the reports take them from this folder. Mara's profile, in the About window, has its texts in `crates/clareza-i18n/locales/*/about.ftl`.

The file names say what each image is:

- `clareza-icon`: the head of the macaw in a white frame, for the program icon. The number is the size in pixels. `.ico` is for Windows, and `.icns`, for macOS, has a margin around the frame.
- `clareza-logomark`: only the head of the macaw.
- `clareza-logotype`: the written name. `small` is the drawing for small sizes.
- `clareza-mara`: Mara, whole.

`light` is for light backgrounds and `dark` for dark ones.

Technical names, such as `clareza.exe`, the `clareza` functions of the scripts and the `.clz` extension, can stay. To be installed side by side with Clareza, a modified version also needs its own `Guid` in `installer/windows.iss` and `APP_ID` in `crates/clareza-app/src/main.rs`, and other names for the program files.
