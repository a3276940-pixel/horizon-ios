//! iOS glue the game's crates can't do themselves (they forbid `unsafe`): the game folder the
//! player picks with the Files picker and keeps across launches, so Horizon can play from an
//! existing Minecraft folder (a PojavLauncher / Amethyst instance) in place instead of a copy,
//! and haptic taps for the touch controls. Elsewhere every function does nothing.

use std::path::{Path, PathBuf};

/// Where the picked folder is remembered: a bookmark in the app's own Documents folder.
fn bookmark_file(documents: &Path) -> PathBuf {
    documents.join("game-folder.bookmark")
}

/// The app's own Documents folder (`$HOME/Documents`).
pub fn documents() -> PathBuf {
    std::env::var_os("HOME")
        .map_or_else(std::env::temp_dir, PathBuf::from)
        .join("Documents")
}

/// A launcher's home holds its game folders under `instances/`: play from `default` (or the
/// only one).
pub fn game_folder_in(picked: &Path) -> PathBuf {
    let instances = picked.join("instances");
    if instances.join("default").is_dir() {
        return instances.join("default");
    }
    let only: Vec<PathBuf> = std::fs::read_dir(&instances)
        .map(|rd| {
            rd.flatten()
                .map(|e| e.path())
                .filter(|p| p.is_dir())
                .collect()
        })
        .unwrap_or_default();
    match only.as_slice() {
        [one] => one.clone(),
        _ => picked.to_owned(),
    }
}

/// Before anything else runs: open the folder picked last time, if any, and make it the game
/// folder (`HORIZON_HOME`). Returns it.
pub fn restore_game_folder() -> Option<PathBuf> {
    let dir = imp::resolve(&bookmark_file(&documents()))?;
    let game = game_folder_in(&dir);
    // SAFETY: called first thing in `main`, before any other thread exists.
    unsafe { std::env::set_var("HORIZON_HOME", &game) };
    Some(game)
}

/// Pojav's runtime menu: choose a Minecraft folder to play from, go back to the app's own
/// folder, or quit (the choice applies from the next start).
pub fn show_menu() {
    imp::show_menu();
}

/// A light (button, tap) or medium (long press) haptic tap.
pub fn haptic(medium: bool) {
    imp::haptic(medium);
}

#[cfg(not(target_os = "ios"))]
mod imp {
    use std::path::{Path, PathBuf};
    pub fn resolve(_: &Path) -> Option<PathBuf> {
        None
    }
    pub fn show_menu() {}
    pub fn haptic(_: bool) {}
}

#[cfg(target_os = "ios")]
mod imp {
    use super::{bookmark_file, documents};
    use block2::RcBlock;
    use objc2::rc::Retained;
    use objc2::runtime::{Bool, NSObject, NSObjectProtocol, ProtocolObject};
    use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send};
    use objc2_foundation::{
        NSArray, NSData, NSString, NSURL, NSURLBookmarkCreationOptions,
        NSURLBookmarkResolutionOptions,
    };
    use objc2_ui_kit::{
        UIAlertAction, UIAlertActionStyle, UIAlertController, UIAlertControllerStyle,
        UIApplication, UIDocumentPickerDelegate, UIDocumentPickerViewController,
        UIImpactFeedbackGenerator, UIImpactFeedbackStyle, UIViewController,
    };
    use objc2_uniform_type_identifiers::{UTType, UTTypeFolder};
    use std::cell::RefCell;
    use std::path::{Path, PathBuf};

    pub fn resolve(file: &Path) -> Option<PathBuf> {
        let bytes = std::fs::read(file).ok()?;
        let data = NSData::with_bytes(&bytes);
        let mut stale = Bool::NO;
        // SAFETY: a bookmark this app made; `stale` outlives the call.
        let url = unsafe {
            NSURL::URLByResolvingBookmarkData_options_relativeToURL_bookmarkDataIsStale_error(
                &data,
                NSURLBookmarkResolutionOptions::empty(),
                None,
                &mut stale,
            )
        }
        .ok()?;
        // Kept open for the life of the app.
        // SAFETY: a URL the user granted through the picker.
        if !unsafe { url.startAccessingSecurityScopedResource() } {
            return None;
        }
        if stale.as_bool() {
            save(&url, file);
        }
        Some(PathBuf::from(url.path()?.to_string()))
    }

    fn save(url: &NSURL, file: &Path) {
        let data = url.bookmarkDataWithOptions_includingResourceValuesForKeys_relativeToURL_error(
            NSURLBookmarkCreationOptions::empty(),
            None,
            None,
        );
        if let Ok(data) = data {
            let _ = std::fs::write(file, data.to_vec());
        }
    }

    thread_local! {
        /// The picker's delegate (the picker only holds it weakly).
        static DELEGATE: RefCell<Option<Retained<PickerDelegate>>> = const { RefCell::new(None) };
    }

    define_class!(
        #[unsafe(super(NSObject))]
        #[thread_kind = MainThreadOnly]
        #[name = "HorizonFolderPickerDelegate"]
        struct PickerDelegate;

        unsafe impl NSObjectProtocol for PickerDelegate {}

        unsafe impl UIDocumentPickerDelegate for PickerDelegate {
            #[unsafe(method(documentPicker:didPickDocumentsAtURLs:))]
            fn picked(&self, _picker: &UIDocumentPickerViewController, urls: &NSArray<NSURL>) {
                if let Some(url) = urls.firstObject() {
                    // SAFETY: the folder the user just picked.
                    unsafe { url.startAccessingSecurityScopedResource() };
                    save(&url, &bookmark_file(&documents()));
                    let name = url
                        .lastPathComponent()
                        .map_or_else(String::new, |n| n.to_string());
                    let mtm = MainThreadMarker::from(self);
                    alert(
                        mtm,
                        "Game folder chosen",
                        &format!(
                            "Horizon will play from \u{201c}{name}\u{201d} (its saves, options and \
                             assets) from the next start. Put the prepared resources there as \
                             \u{201c}resources\u{201d}, or leave them in Horizon's own folder."
                        ),
                    );
                }
            }
        }
    );

    impl PickerDelegate {
        fn new(mtm: MainThreadMarker) -> Retained<Self> {
            let this = Self::alloc(mtm).set_ivars(());
            // SAFETY: NSObject's init.
            unsafe { msg_send![super(this), init] }
        }
    }

    fn root(mtm: MainThreadMarker) -> Option<Retained<UIViewController>> {
        #[allow(deprecated)]
        let window = UIApplication::sharedApplication(mtm).keyWindow()?;
        window.rootViewController()
    }

    fn present(mtm: MainThreadMarker, vc: &UIViewController) {
        if let Some(root) = root(mtm) {
            root.presentViewController_animated_completion(vc, true, None);
        }
    }

    fn alert(mtm: MainThreadMarker, title: &str, message: &str) {
        let a = UIAlertController::alertControllerWithTitle_message_preferredStyle(
            Some(&NSString::from_str(title)),
            Some(&NSString::from_str(message)),
            UIAlertControllerStyle::Alert,
            mtm,
        );
        a.addAction(&action(mtm, "OK", UIAlertActionStyle::Cancel, || {}));
        present(mtm, &a);
    }

    fn action(
        mtm: MainThreadMarker,
        title: &str,
        style: UIAlertActionStyle,
        f: impl Fn() + 'static,
    ) -> Retained<UIAlertAction> {
        let block = RcBlock::new(move |_: std::ptr::NonNull<UIAlertAction>| f());
        UIAlertAction::actionWithTitle_style_handler(
            Some(&NSString::from_str(title)),
            style,
            Some(&block),
            mtm,
        )
    }

    fn pick(mtm: MainThreadMarker) {
        // SAFETY: the public.folder type constant.
        let folder: &UTType = unsafe { UTTypeFolder };
        let types = NSArray::from_slice(&[folder]);
        let picker = UIDocumentPickerViewController::initForOpeningContentTypes(
            UIDocumentPickerViewController::alloc(mtm),
            &types,
        );
        let delegate = PickerDelegate::new(mtm);
        // The picker holds its delegate weakly: DELEGATE keeps it alive.
        picker.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
        DELEGATE.with(|d| *d.borrow_mut() = Some(delegate));
        present(mtm, &picker);
    }

    pub fn show_menu() {
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        let current = std::fs::read(bookmark_file(&documents()))
            .is_ok()
            .then_some("Playing from a chosen folder.")
            .unwrap_or("Playing from Horizon's own folder (Files › On My iPad › Horizon).");
        let a = UIAlertController::alertControllerWithTitle_message_preferredStyle(
            Some(&NSString::from_str("Horizon")),
            Some(&NSString::from_str(current)),
            UIAlertControllerStyle::Alert,
            mtm,
        );
        a.addAction(&action(
            mtm,
            "Choose Minecraft folder…",
            UIAlertActionStyle::Default,
            move || pick(mtm),
        ));
        a.addAction(&action(
            mtm,
            "Use Horizon's own folder",
            UIAlertActionStyle::Default,
            move || {
                let _ = std::fs::remove_file(bookmark_file(&documents()));
                alert(mtm, "Horizon's own folder", "Used from the next start.");
            },
        ));
        a.addAction(&action(
            mtm,
            "Quit Horizon",
            UIAlertActionStyle::Destructive,
            || std::process::exit(0),
        ));
        a.addAction(&action(mtm, "Cancel", UIAlertActionStyle::Cancel, || {}));
        present(mtm, &a);
    }

    pub fn haptic(medium: bool) {
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        let style = if medium {
            UIImpactFeedbackStyle::Medium
        } else {
            UIImpactFeedbackStyle::Light
        };
        // initWithStyle:forView: is iOS 17 only.
        #[allow(deprecated)]
        let g =
            UIImpactFeedbackGenerator::initWithStyle(UIImpactFeedbackGenerator::alloc(mtm), style);
        g.impactOccurred();
    }
}
